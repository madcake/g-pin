use crate::api::PinterestClient;
use crate::api::retry::{RetryConfig, execute_request_with_retry};
use anyhow::{Result, anyhow};
use serde_json::json;
use std::future::Future;
use std::path::Path;

pub const REPIN_ENDPOINT: &str = "https://www.pinterest.com/resource/RepinResource/create/";
pub const CREATE_PIN_ENDPOINT: &str = "https://www.pinterest.com/resource/PinResource/create/";
pub const DELETE_PIN_ENDPOINT: &str = "https://www.pinterest.com/resource/PinResource/delete/";
pub const UPLOAD_IMAGE_ENDPOINT: &str = "https://www.pinterest.com/upload-image/";
pub const MAX_UPLOAD_IMAGE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatePinMethod {
    Scraped,
    Uploaded,
}

impl CreatePinMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            CreatePinMethod::Scraped => "scraped",
            CreatePinMethod::Uploaded => "uploaded",
        }
    }
}

pub fn image_mime_for_path(path: &Path) -> Result<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => Ok("image/jpeg"),
        "png" => Ok("image/png"),
        "webp" => Ok("image/webp"),
        "gif" => Ok("image/gif"),
        other => Err(anyhow!(
            "Неподдерживаемый формат изображения (.{}). Используйте JPG, PNG, WEBP или GIF.",
            if other.is_empty() {
                "без расширения"
            } else {
                other
            }
        )),
    }
}

pub fn parse_upload_image_response(status: reqwest::StatusCode, body: &str) -> Result<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(anyhow!(
            "Ошибка загрузки изображения: пустой ответ сервера (HTTP {})",
            status
        ));
    }

    let resp: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(val) => val,
        Err(_) => {
            return Err(anyhow!(
                "Ошибка загрузки изображения: HTTP {}, неожиданный не-JSON ответ ({})",
                status,
                &trimmed[..trimmed.len().min(120)]
            ));
        }
    };

    if let Some(err_msg) = resp["error"]
        .as_str()
        .or_else(|| resp["error"]["message"].as_str())
        .or_else(|| resp["message"].as_str())
        .or_else(|| resp["resource_response"]["error"]["message"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return Err(anyhow!(
            "Ошибка загрузки изображения (HTTP {}): {}",
            status,
            err_msg
        ));
    }

    if !status.is_success() {
        return Err(anyhow!("Ошибка загрузки изображения: HTTP {}", status));
    }

    if resp.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return Err(anyhow!(
            "Ошибка загрузки изображения: сервер отклонил файл"
        ));
    }

    let image_url = resp["image_url"]
        .as_str()
        .or_else(|| resp["data"]["image_url"].as_str())
        .or_else(|| resp["data"]["url"].as_str())
        .or_else(|| resp["resource_response"]["data"]["image_url"].as_str())
        .or_else(|| resp["resource_response"]["data"]["url"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Ошибка загрузки изображения: сервер не вернул image_url"))?;

    Ok(image_url.to_string())
}

pub fn parse_mutation_response(
    status: reqwest::StatusCode,
    body: &str,
    action_label: &str,
) -> Result<()> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(anyhow!(
            "Ошибка {}: пустой ответ сервера (HTTP {})",
            action_label,
            status
        ));
    }

    let resp: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(val) => val,
        Err(_) => {
            return Err(anyhow!(
                "Ошибка {}: HTTP {}, неожиданный не-JSON ответ ({})",
                action_label,
                status,
                &trimmed[..trimmed.len().min(120)]
            ));
        }
    };

    let err = &resp["resource_response"]["error"];
    if !err.is_null() {
        let err_msg = err["message"]
            .as_str()
            .or_else(|| err["message_detail"].as_str())
            .or_else(|| err.as_str())
            .unwrap_or("отклонено сервером Pinterest");
        return Err(anyhow!(
            "Ошибка {} (HTTP {}): {}",
            action_label,
            status,
            err_msg
        ));
    }

    if !status.is_success() {
        return Err(anyhow!("Ошибка {}: HTTP {}", action_label, status));
    }

    if resp["resource_response"]["status"].as_str() == Some("failure") {
        return Err(anyhow!(
            "Ошибка {}: сервер вернул статус failure",
            action_label
        ));
    }

    if resp.get("resource_response").is_none() {
        return Err(anyhow!(
            "Ошибка {}: некорректная структура ответа сервера",
            action_label
        ));
    }

    Ok(())
}

impl PinterestClient {
    async fn execute_mutation_request(
        &self,
        req: reqwest::Request,
    ) -> Result<(reqwest::StatusCode, String)> {
        let res = execute_request_with_retry(&self.http, req, &RetryConfig::default()).await?;
        let status = res.status();
        let body = res.text().await?;
        Ok((status, body))
    }

    pub fn build_repin_request(
        &self,
        post_url: &str,
        board_id: &str,
        pin_id: &str,
    ) -> Result<reqwest::Request> {
        self.build_repin_request_with_section(post_url, board_id, None, pin_id)
    }

    pub fn build_repin_request_with_section(
        &self,
        post_url: &str,
        board_id: &str,
        section_id: Option<&str>,
        pin_id: &str,
    ) -> Result<reqwest::Request> {
        let board_id = board_id.trim();
        let pin_id = pin_id.trim();
        if board_id.is_empty() {
            return Err(anyhow!("Не указан ID доски для репина"));
        }
        if pin_id.is_empty() {
            return Err(anyhow!("Не указан ID пина для репина"));
        }

        let mut options = json!({
            "board_id": board_id,
            "pin_id": pin_id,
        });
        if let Some(sec_id) = section_id.map(str::trim).filter(|s| !s.is_empty()) {
            options["section"] = json!(sec_id);
        }

        let data_param = json!({
            "options": options,
            "context": {}
        });

        Ok(self
            .http
            .post(post_url)
            .form(&[
                ("source_url", format!("/pin/{}/", pin_id)),
                ("data", data_param.to_string()),
            ])
            .build()?)
    }

    pub async fn repin(&self, board_id: &str, pin_id: &str) -> Result<()> {
        self.repin_to_section(board_id, None, pin_id).await
    }

    pub async fn repin_to_section(
        &self,
        board_id: &str,
        section_id: Option<&str>,
        pin_id: &str,
    ) -> Result<()> {
        self.repin_to_section_with(REPIN_ENDPOINT, board_id, section_id, pin_id, |req| {
            let client = self.clone();
            async move { client.execute_mutation_request(req).await }
        })
        .await
    }

    pub async fn repin_with<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        pin_id: &str,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        self.repin_to_section_with(post_url, board_id, None, pin_id, executor)
            .await
    }

    pub async fn repin_to_section_with<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        section_id: Option<&str>,
        pin_id: &str,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let req = self.build_repin_request_with_section(post_url, board_id, section_id, pin_id)?;
        let (status, body) = executor(req).await?;
        parse_mutation_response(status, &body, "репина")
    }

    pub fn build_upload_image_request_from_bytes(
        &self,
        upload_url: &str,
        file_name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<reqwest::Request> {
        if bytes.is_empty() {
            return Err(anyhow!("Выбранный файл изображения пуст."));
        }
        if bytes.len() > MAX_UPLOAD_IMAGE_BYTES {
            return Err(anyhow!("Размер изображения превышает лимит 32 МБ."));
        }

        let safe_name = Path::new(file_name)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or("image.jpg")
            .to_string();

        let part = reqwest::multipart::Part::bytes(bytes)
            .file_name(safe_name)
            .mime_str(mime)?;
        let form = reqwest::multipart::Form::new().part("img", part);

        Ok(self
            .http
            .post(upload_url)
            .header("X-UPLOAD-SOURCE", "partner_uploader")
            .multipart(form)
            .build()?)
    }

    pub async fn upload_image(&self, file_path: &Path) -> Result<String> {
        self.upload_image_with(UPLOAD_IMAGE_ENDPOINT, file_path, |req| {
            let client = self.clone();
            async move { client.execute_mutation_request(req).await }
        })
        .await
    }

    pub async fn upload_image_with<F, Fut>(
        &self,
        upload_url: &str,
        file_path: &Path,
        executor: F,
    ) -> Result<String>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let mime = image_mime_for_path(file_path)?;
        let file_name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.jpg");
        let bytes = tokio::fs::read(file_path).await.map_err(|e| {
            anyhow!(
                "Не удалось прочитать файл {}: {}",
                file_path.display(),
                e
            )
        })?;
        let req =
            self.build_upload_image_request_from_bytes(upload_url, file_name, mime, bytes)?;
        let (status, body) = executor(req).await?;
        parse_upload_image_response(status, &body)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_create_pin_request_with_section(
        &self,
        post_url: &str,
        board_id: &str,
        section_id: Option<&str>,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        method: CreatePinMethod,
    ) -> Result<reqwest::Request> {
        let mut options = json!({
            "board_id": board_id,
            "image_url": image_url,
            "title": title,
            "description": description,
            "link": link,
            "method": method.as_str()
        });
        if let Some(sec_id) = section_id.map(str::trim).filter(|s| !s.is_empty()) {
            options["section"] = json!(sec_id);
        }
        let data_param = json!({
            "options": options,
            "context": {}
        });

        Ok(self
            .http
            .post(post_url)
            .form(&[
                ("source_url", "/pin-builder/".to_string()),
                ("data", data_param.to_string()),
            ])
            .build()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_create_pin_request_with_method(
        &self,
        post_url: &str,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        method: CreatePinMethod,
    ) -> Result<reqwest::Request> {
        self.build_create_pin_request_with_section(
            post_url,
            board_id,
            None,
            image_url,
            title,
            description,
            link,
            method,
        )
    }

    pub fn build_create_pin_request(
        &self,
        post_url: &str,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<reqwest::Request> {
        self.build_create_pin_request_with_method(
            post_url,
            board_id,
            image_url,
            title,
            description,
            link,
            CreatePinMethod::Scraped,
        )
    }

    pub async fn create_pin_from_url(
        &self,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<()> {
        self.create_pin_to_section_from_url(board_id, None, image_url, title, description, link)
            .await
    }

    pub async fn create_pin_to_section_from_url(
        &self,
        board_id: &str,
        section_id: Option<&str>,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<()> {
        self.create_pin_with_method_and_section(
            board_id,
            section_id,
            image_url,
            title,
            description,
            link,
            CreatePinMethod::Scraped,
        )
        .await
    }

    pub async fn create_pin_with_method(
        &self,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        method: CreatePinMethod,
    ) -> Result<()> {
        self.create_pin_with_method_and_section(
            board_id,
            None,
            image_url,
            title,
            description,
            link,
            method,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pin_with_method_and_section(
        &self,
        board_id: &str,
        section_id: Option<&str>,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        method: CreatePinMethod,
    ) -> Result<()> {
        self.create_pin_with_section_and_executor(
            CREATE_PIN_ENDPOINT,
            board_id,
            section_id,
            image_url,
            title,
            description,
            link,
            method,
            |req| {
                let client = self.clone();
                async move { client.execute_mutation_request(req).await }
            },
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pin_from_url_with<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        self.create_pin_with_method_and_executor(
            post_url,
            board_id,
            image_url,
            title,
            description,
            link,
            CreatePinMethod::Scraped,
            executor,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pin_with_method_and_executor<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        method: CreatePinMethod,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        self.create_pin_with_section_and_executor(
            post_url,
            board_id,
            None,
            image_url,
            title,
            description,
            link,
            method,
            executor,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pin_with_section_and_executor<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        section_id: Option<&str>,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        method: CreatePinMethod,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let req = self.build_create_pin_request_with_section(
            post_url,
            board_id,
            section_id,
            image_url,
            title,
            description,
            link,
            method,
        )?;
        let (status, body) = executor(req).await?;
        parse_mutation_response(status, &body, "создания пина")
    }

    pub async fn create_pin_from_local_file(
        &self,
        board_id: &str,
        file_path: &Path,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<()> {
        self.create_pin_to_section_from_local_file(
            board_id,
            None,
            file_path,
            title,
            description,
            link,
        )
        .await
    }

    pub async fn create_pin_to_section_from_local_file(
        &self,
        board_id: &str,
        section_id: Option<&str>,
        file_path: &Path,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<()> {
        let uploaded_url = self.upload_image(file_path).await?;
        self.create_pin_with_method_and_section(
            board_id,
            section_id,
            &uploaded_url,
            title,
            description,
            link,
            CreatePinMethod::Uploaded,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pin_from_local_file_with<F, Fut>(
        &self,
        upload_url: &str,
        create_url: &str,
        board_id: &str,
        file_path: &Path,
        title: &str,
        description: &str,
        link: &str,
        mut executor: F,
    ) -> Result<()>
    where
        F: FnMut(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let uploaded_url = self
            .upload_image_with(upload_url, file_path, &mut executor)
            .await?;
        self.create_pin_with_method_and_executor(
            create_url,
            board_id,
            &uploaded_url,
            title,
            description,
            link,
            CreatePinMethod::Uploaded,
            executor,
        )
        .await
    }

    pub fn build_delete_pin_request(
        &self,
        post_url: &str,
        pin_id: &str,
        board_id: Option<&str>,
    ) -> Result<reqwest::Request> {
        let pin_id = pin_id.trim();
        if pin_id.is_empty() {
            return Err(anyhow!("Не указан ID пина для удаления"));
        }

        let mut options = json!({
            "id": pin_id,
        });
        if let Some(board_id) = board_id.map(str::trim).filter(|id| !id.is_empty()) {
            options["board_id"] = json!(board_id);
        }

        let data_param = json!({
            "options": options,
            "context": {}
        });

        Ok(self
            .http
            .post(post_url)
            .form(&[
                ("source_url", format!("/pin/{}/", pin_id)),
                ("data", data_param.to_string()),
            ])
            .build()?)
    }

    pub async fn delete_pin(&self, pin_id: &str, board_id: Option<&str>) -> Result<()> {
        self.delete_pin_with(DELETE_PIN_ENDPOINT, pin_id, board_id, |req| {
            let client = self.clone();
            async move { client.execute_mutation_request(req).await }
        })
        .await
    }

    pub async fn delete_pin_with<F, Fut>(
        &self,
        post_url: &str,
        pin_id: &str,
        board_id: Option<&str>,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let req = self.build_delete_pin_request(post_url, pin_id, board_id)?;
        let (status, body) = executor(req).await?;
        parse_mutation_response(status, &body, "удаления пина")
    }
}
