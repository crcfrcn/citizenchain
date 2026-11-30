//! 桥接阻塞任务并统一传播线程完成和错误。 / Bridge blocking tasks and spread thread completions and errors uniformly.

pub async fn join_blocking_task<T>(
    task: &'static str,
    result: tauri::async_runtime::JoinHandle<Result<T, String>>,
) -> Result<T, String> {
    result
        .await
        .map_err(|e| format!("{task} join failed: {e}"))?
}
