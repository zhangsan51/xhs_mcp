//! 认证服务 —— 纯 Rust 实现（无 Python、无浏览器）。
//!
//! 当凭据缺失或失效时，调用方应使用 `/api/auth/qrcode/*` 系列接口，
//! 不再自动启动浏览器。

use anyhow::{anyhow, Result};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

use crate::auth::{CredentialStorage, UserCredentials};

pub struct AuthService {
    storage: CredentialStorage,
    cached_credentials: Arc<RwLock<Option<UserCredentials>>>,
}

impl AuthService {
    pub async fn new(storage_path: PathBuf) -> Result<Self> {
        let storage = CredentialStorage::new(storage_path).await?;
        let cached = storage.get_active_credentials().await?;
        if cached.is_some() {
            info!("Loaded existing credentials from storage");
        }
        Ok(Self {
            storage,
            cached_credentials: Arc::new(RwLock::new(cached)),
        })
    }

    /// 被动读取凭据。未登录时返回 `None`，**不会**自动启动任何东西。
    pub async fn try_get_credentials(&self) -> Result<Option<UserCredentials>> {
        {
            let cache = self.cached_credentials.read().await;
            if let Some(ref creds) = *cache {
                if creds.is_valid && !creds.is_potentially_expired() {
                    return Ok(Some(creds.clone()));
                }
            }
        }
        if let Some(creds) = self.storage.get_active_credentials().await? {
            let mut cache = self.cached_credentials.write().await;
            *cache = Some(creds.clone());
            return Ok(Some(creds));
        }
        Ok(None)
    }

    /// 取凭据；没有时返回错误，提示走二维码登录流程。
    pub async fn get_credentials(&self) -> Result<UserCredentials> {
        if let Some(creds) = self.try_get_credentials().await? {
            return Ok(creds);
        }
        Err(anyhow!(
            "No valid credentials. Please complete QR login via \
             /api/auth/guest-init -> /api/auth/qrcode/create -> /api/auth/qrcode/status."
        ))
    }

    /// 把当前凭据标记为失效。
    pub async fn invalidate_credentials(&self) -> Result<()> {
        self.storage.invalidate_all().await?;
        let mut cache = self.cached_credentials.write().await;
        *cache = None;
        Ok(())
    }

    /// 保存新凭据（通常在二维码登录成功后调用）。
    pub async fn save_credentials(&self, creds: &UserCredentials) -> Result<()> {
        self.storage.save_credentials(creds).await?;
        let mut cache = self.cached_credentials.write().await;
        *cache = Some(creds.clone());
        info!("Saved credentials for user: {}", creds.user_id);
        Ok(())
    }
}
