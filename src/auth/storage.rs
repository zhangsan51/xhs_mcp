//! 基于 JSON 文件的凭据存储
//!
//! 把凭据存放在项目根目录的 `cookie.json` 中。

use anyhow::Result;
use std::path::PathBuf;
use tracing::{info, warn};

use super::credentials::UserCredentials;



/// 基于 JSON 文件的凭据存储
pub struct CredentialStorage {
    file_path: PathBuf,
}

impl CredentialStorage {
    /// 新建一个存储实例
    pub async fn new(file_path: PathBuf) -> Result<Self> {
        info!("使用 JSON 凭据存储: {}", file_path.display());
        Ok(Self { file_path })
    }

    /// 取出当前处于有效状态的凭据
    pub async fn get_active_credentials(&self) -> Result<Option<UserCredentials>> {
        if !self.file_path.exists() {
            info!("未找到 cookie.json 文件");
            return Ok(None);
        }

        let content = tokio::fs::read_to_string(&self.file_path).await?;
        let creds: UserCredentials = serde_json::from_str(&content)?;

        if creds.is_valid {
            info!("Found active credentials for user: {}", creds.user_id);
            Ok(Some(creds))
        } else {
            info!("Found credentials but marked as invalid");
            Ok(None)
        }
    }

    /// 保存或更新凭据
    pub async fn save_credentials(&self, creds: &UserCredentials) -> Result<()> {
        let content = serde_json::to_string_pretty(creds)?;
        tokio::fs::write(&self.file_path, content).await?;
        info!("Saved credentials for user: {} to {}", creds.user_id, self.file_path.display());
        Ok(())
    }

    /// 把所有凭据标记为失效
    pub async fn invalidate_all(&self) -> Result<()> {
        if !self.file_path.exists() {
            return Ok(());
        }

        let content = tokio::fs::read_to_string(&self.file_path).await?;
        let mut creds: UserCredentials = serde_json::from_str(&content)?;

        if creds.is_valid {
            creds.invalidate();
            let content = serde_json::to_string_pretty(&creds)?;
            tokio::fs::write(&self.file_path, content).await?;
            warn!("Invalidated credentials for user: {}", creds.user_id);
        }

        Ok(())
    }
}
