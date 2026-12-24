use grab_pinterest::state::tabs::{
    SavePinOutcome, execute_pin_save, pin_save_status_message, prepare_pin_save_prompt_args,
    suggested_pin_filename,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

fn unique_temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "grab_pinterest_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn suggested_pin_filename_preserves_image_extension_and_sanitizes_id() {
    assert_eq!(
        suggested_pin_filename("12345", std::path::Path::new("/tmp/orig.png")),
        "pin_12345.png"
    );
    assert_eq!(
        suggested_pin_filename("98/76", std::path::Path::new("/tmp/orig.WEBP")),
        "pin_9876.webp"
    );
    assert_eq!(
        suggested_pin_filename("abc_1", std::path::Path::new("/tmp/cache_blob")),
        "pin_abc_1.jpg"
    );
    let (_dir, fname) = prepare_pin_save_prompt_args("42", std::path::Path::new("/tmp/a.gif"));
    assert_eq!(fname, "pin_42.gif");
}

#[test]
fn execute_pin_save_copies_handles_cancel_and_missing_source() {
    let dir = unique_temp_dir("save_unit");
    let src = dir.join("source.png");
    let dest = dir.join("exported.png");
    let bytes = b"fake-png-bytes-123456";
    std::fs::write(&src, bytes).expect("write source");

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build tokio runtime");

    // 1. Успешное сохранение по выбранному пути
    let dest_for_prompt = dest.clone();
    let ok_res = rt.block_on(execute_pin_save(
        Some(src.clone()),
        async move { Ok(Some(dest_for_prompt)) },
        rt.handle().clone(),
    ));
    assert_eq!(
        ok_res.as_ref().ok(),
        Some(&SavePinOutcome::Saved(dest.clone()))
    );
    assert_eq!(std::fs::read(&dest).expect("read exported"), bytes);
    assert_eq!(
        pin_save_status_message(&ok_res).as_deref(),
        Some("Сохранено: exported.png")
    );

    // 2. Отмена диалога пользователем не создаёт файл
    let cancel_res = rt.block_on(execute_pin_save(
        Some(src.clone()),
        async { Ok(None) },
        rt.handle().clone(),
    ));
    assert_eq!(
        cancel_res.as_ref().ok(),
        Some(&SavePinOutcome::Cancelled)
    );
    assert_eq!(pin_save_status_message(&cancel_res), None);

    // 3. Отсутствующий исходник корректно сообщает статус
    let missing_res = rt.block_on(execute_pin_save(
        None,
        async { Ok(Some(dir.join("unused.png"))) },
        rt.handle().clone(),
    ));
    assert_eq!(
        missing_res.as_ref().ok(),
        Some(&SavePinOutcome::MissingSource)
    );
    assert_eq!(
        pin_save_status_message(&missing_res).as_deref(),
        Some("Изображение ещё не загружено")
    );

    // 4. Ошибка диалога возвращается без паники
    let err_res = rt.block_on(execute_pin_save(
        Some(src),
        async { Err(anyhow::anyhow!("dialog closed")) },
        rt.handle().clone(),
    ));
    assert!(err_res.is_err());
    assert!(
        pin_save_status_message(&err_res)
            .as_deref()
            .is_some_and(|m| m.starts_with("Ошибка сохранения:"))
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[derive(Default)]
struct SimulatedAppCellState {
    orig_loaded: bool,
    status_text: String,
}

/// Регрессионный тест на краш `RefCell already borrowed`:
/// имитирует активное мутабельное заимствование `AppCell` (как в `Window::dispatch_event`
/// при клике по кнопке «Скачать оригинал») с одновременной фоновой задачей из `open_pin_in_tab`.
/// Отложенное планирование диалога и копирования гарантирует, что ни диалог, ни `borrow_mut()`
/// из фоновых задач не выполняются внутри активного listener-заимствования.
#[test]
fn deferred_pin_save_never_collides_with_active_app_cell_borrow() {
    let dir = unique_temp_dir("save_reborrow");
    let src = dir.join("cached_orig.jpg");
    let dest = dir.join("saved_orig.jpg");
    let payload = b"jpeg-payload-for-reborrow-regression-test";
    std::fs::write(&src, payload).expect("write src");

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build runtime");
    let rt_handle = rt.handle().clone();
    let local = tokio::task::LocalSet::new();

    let app_cell = Rc::new(RefCell::new(SimulatedAppCellState::default()));

    // Шаг 1: как в Window::dispatch_event, удерживаем borrow_mut на состоянии приложения.
    {
        let _dispatch_borrow = app_cell.borrow_mut();

        // Фоновая задача open_pin_in_tab готова обновить состояние после завершения загрузки.
        let app_for_bg = Rc::clone(&app_cell);
        local.spawn_local(async move {
            let mut app = app_for_bg
                .try_borrow_mut()
                .expect("AppCell не должен быть заблокирован вложенным runModal()");
            app.orig_loaded = true;
        });

        // Обработчик клика "Скачать оригинал" только планирует асинхронное сохранение и
        // возвращает управление без синхронного runModal().
        let (prompt_tx, prompt_rx) = tokio::sync::oneshot::channel();
        let app_for_save = Rc::clone(&app_cell);
        let rt_for_save = rt_handle.clone();
        local.spawn_local(async move {
            let res = execute_pin_save(
                Some(src),
                async move {
                    prompt_rx
                        .await
                        .map_err(|_| anyhow::anyhow!("canceled"))?
                },
                rt_for_save,
            )
            .await;

            if let Some(msg) = pin_save_status_message(&res) {
                let mut app = app_for_save
                    .try_borrow_mut()
                    .expect("AppCell свободен при обновлении статуса после сохранения");
                app.status_text = msg;
            }
        });

        // Даже если ответ от системного completionHandler приходит через канал, listener
        // немедленно завершается и освобождает _dispatch_borrow до исполнения задач.
        let _ = prompt_tx.send(Ok(Some(dest.clone())));
    }

    // Шаг 2: после выхода из listener-скопа event loop безопасно прогоняет обе задачи.
    rt.block_on(local);

    let state = app_cell.borrow();
    assert!(state.orig_loaded);
    assert_eq!(state.status_text, "Сохранено: saved_orig.jpg");
    assert_eq!(std::fs::read(&dest).expect("read saved"), payload);

    let _ = std::fs::remove_dir_all(dir);
}
