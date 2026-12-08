/*
 * ============================================================================
 * LOGGING MODULE - Cấu hình hệ thống ghi log cho ứng dụng
 * ============================================================================
 *
 * Module này cung cấp hệ thống logging linh hoạt với 2 định dạng:
 * - Pretty: Log dạng text đẹp, có màu, dễ đọc (dùng khi development)
 * - Json: Log dạng JSON, máy có thể parse (dùng khi production)
 *
 * CÁC THÀNH PHẦN CHÍNH:
 *
 * 1. LogFormat (enum):
 *    - Định nghĩa 2 kiểu format log: Pretty và Json
 *    - Implement FromStr để có thể parse từ string (ví dụ: "pretty".parse())
 *
 * 2. DEFAULT_FILTER:
 *    - Bộ lọc log mặc định: "info,sqlx::postgres::notice=warn"
 *    - Hiển thị log từ mức info trở lên
 *    - Riêng sqlx::postgres::notice chỉ hiển thị từ mức warn (tránh spam)
 *
 * 3. init() function:
 *    - Khởi tạo hệ thống logging với format được chỉ định
 *    - Ưu tiên đọc biến môi trường RUST_LOG, nếu không có thì dùng DEFAULT_FILTER
 *    - Chỉ có thể gọi 1 lần duy nhất trong vòng đời ứng dụng
 *
 * CÁCH SỬ DỤNG:
 *
 * // Trong main.rs:
 * tracing::init(LogFormat::Pretty).expect("Failed to init logging");
 *
 * // Hoặc đọc từ biến môi trường:
 * let format = std::env::var("LOG_FORMAT")
 *     .unwrap_or("pretty".to_string())
 *     .parse()
 *     .unwrap();
 * tracing::init(format).expect("Failed to init logging");
 *
 * // Ghi log:
 * tracing::info!("Thông báo");
 * tracing::warn!("Cảnh báo");
 * tracing::error!("Lỗi");
 *
 * OVERRIDE LOG LEVEL qua biến môi trường:
 *
 * RUST_LOG=debug cargo run          # Debug tất cả
 * RUST_LOG=my_app=debug cargo run   # Debug chỉ module my_app
 * RUST_LOG=sqlx=info cargo run      # Chỉ info từ sqlx
 *
 * SO SÁNH PRETTY vs JSON:
 *
 * Pretty (Development):
 *   2024-01-15T10:30:45Z  INFO  my_app: đã insert profile profile=Profile { ... }
 *   → Dễ đọc, có màu, căn đẹp
 *
 * Json (Production):
 *   {"timestamp":"2024-01-15T10:30:45Z","level":"INFO","message":"đã insert profile",...}
 *   → Dễ parse, tích hợp ELK/CloudWatch/Grafana
 *
 * ============================================================================
 */
use std::str::FromStr;

use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Pretty,
    Json,
}

impl FromStr for LogFormat {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "pretty" => Ok(LogFormat::Pretty),
            "json" => Ok(LogFormat::Json),
            _ => Err(()),
        }
    }
}

pub const DEFAULT_FILTER: &str = "info,sqlx::postgres::notice=warn";

pub fn init(format: LogFormat) -> Result<(), tracing_subscriber::util::TryInitError> {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let registry = tracing_subscriber::registry().with(filter);

    match format {
        LogFormat::Pretty => registry.with(tracing_subscriber::fmt::layer()).try_init(),
        LogFormat::Json => registry
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .flatten_event(true)
                    .with_current_span(true)
                    .with_span_list(false),
            )
            .try_init(),
    }
}
