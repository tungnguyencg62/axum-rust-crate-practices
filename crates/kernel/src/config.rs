/*
 * ============================================================================
 * CONFIG MODULE - Luồng hoạt động
 * ============================================================================
 *
 * 1. Env::parse() được gọi
 *    → Tạo Env { problems: Vec::new() }  (vector rỗng)
 *
 * 2. Closure chạy, gọi các hàm như required(), or(), optional()
 *
 * 3. Mỗi hàm gọi raw() → std::env::var(key)
 *    → raw() trả về Option<String>:
 *      - Biến không tồn tại → None
 *      - Biến rỗng → None
 *      - Biến có giá trị → Some("value")
 *
 * 4. Nếu raw() trả về Some("value"):
 *    → Gọi parse_value() để convert string sang kiểu dữ liệu
 *    → parse_value() gọi value.parse::<T>()
 *    → Rust tự suy ra T từ context (ví dụ: let port: u16 = ... → T = u16)
 *    → Parse thành công → Some(parsed_value)
 *    → Parse lỗi → problems.push("key: invalid value") + None
 *
 * 5. Nếu raw() trả về None:
 *    - required() → problems.push("key: required but not set") + T::default()
 *    - or() → trả về default value
 *    - optional() → trả về None
 *
 * 6. Closure build xong KernelConfig (dù có lỗi hay không)
 *
 * 7. Env::parse() kiểm tra problems:
 *    - problems.is_empty() → Ok(KernelConfig)
 *    - problems không rỗng → Err(ConfigError { problems })
 *
 * ============================================================================
 */
use core::fmt;
use std::{
    env::VarError,
    net::{IpAddr, Ipv4Addr},
    str::FromStr,
    time::Duration,
};

use crate::logging::LogFormat;

#[derive(Debug, thiserror::Error)]
#[error("invalid configuration:\n  - {}", .problems.join("\n  - "))]
pub struct ConfigError {
    pub problems: Vec<String>,
}

pub struct Env {
    problems: Vec<String>,
}
impl Env {
    pub fn parse<T>(build: impl FnOnce(&mut Env) -> T) -> Result<T, ConfigError> {
        let mut env = Env {
            problems: Vec::new(),
        };
        let value = build(&mut env);

        if env.problems.is_empty() {
            Ok(value)
        } else {
            Err(ConfigError {
                problems: env.problems,
            })
        }
    }

    pub fn required<T: FromStr + Default>(&mut self, key: &str) -> T {
        match self.raw(key) {
            Some(value) => self.parse_value(key, &value).unwrap_or_default(),
            None => {
                self.problems.push(format!("{key}: required but not set"));
                T::default()
            }
        }
    }

    pub fn optional<T: FromStr>(&mut self, key: &str) -> Option<T> {
        let value = self.raw(key)?;
        self.parse_value(key, &value)
    }

    pub fn or<T: FromStr>(&mut self, key: &str, default: T) -> T {
        match self.raw(key) {
            Some(value) => self.parse_value(key, &value).unwrap_or(default),
            None => default,
        }
    }

    pub fn secs(&mut self, key: &str, default_secs: u64) -> Duration {
        Duration::from_secs(self.or(key, default_secs))
    }

    pub fn invalid(&mut self, key: &str, reason: impl fmt::Display) {
        self.problems.push(format!("{key}: {reason}"));
    }

    fn raw(&mut self, key: &str) -> Option<String> {
        match std::env::var(key) {
            Ok(value) if value.trim().is_empty() => None,
            Ok(value) => Some(value),
            Err(VarError::NotPresent) => None,
            Err(VarError::NotUnicode(_)) => {
                self.problems
                    .push(format!("{key}: value is not valid UTF-8"));
                None
            }
        }
    }
    fn parse_value<T: FromStr>(&mut self, key: &str, value: &str) -> Option<T> {
        match value.trim().parse() {
            Ok(parsed) => Some(parsed),
            Err(_) => {
                self.problems.push(format!("{key}: invalid value"));
                None
            }
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl FromStr for Secret {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(s.to_string()))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum AppEnv {
    #[default]
    Development,
    Production,
}

impl AppEnv {
    pub fn is_production(self) -> bool {
        self == AppEnv::Production
    }
}

impl FromStr for AppEnv {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "development" => Ok(AppEnv::Development),
            "production" => Ok(AppEnv::Production),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct KernelConfig {
    pub env: AppEnv,
    pub host: IpAddr,
    pub port: u16,
    pub log_format: LogFormat,
    pub shutdown_timeout: Duration,
    pub db: DbConfig,
}

#[derive(Debug, Clone)]
pub struct DbConfig {
    pub url: Secret,
    pub max_connections: u32,
    pub acquire_timeout: Duration,
    pub migrate_on_start: bool,
}

impl KernelConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Env::parse(|env| {
            let app_env = env.or("APP_ENV", AppEnv::Development);
            let default_log_format = if app_env.is_production() {
                LogFormat::Json
            } else {
                LogFormat::Pretty
            };
            let max_connections = env.or("DB_MAX_CONNECTIONS", 10u32);
            if max_connections == 0 {
                env.invalid("DB_MAX_CONNECTIONS", "must be at least 1");
            }
            KernelConfig {
                env: app_env,
                host: env.or("HOST", IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
                port: env.or("PORT", 3000),
                log_format: env.or("LOG_FORMAT", default_log_format),
                shutdown_timeout: env.secs("SHUTDOWN_TIMEOUT_SECS", 30),
                db: DbConfig {
                    url: env.required("DATABASE_URL"),
                    max_connections,
                    acquire_timeout: env.secs("DB_ACQUIRE_TIMEOUT_SECS", 5),
                    migrate_on_start: env.or("DB_MIGRATE_ON_START", true),
                },
            }
        })
    }
}
