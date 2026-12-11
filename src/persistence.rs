use crate::model::{Job, JobStatus, PendingJob, Settings};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Saved {
    pub settings: Settings,
    pub jobs: Vec<Job>,
    pub queue: Vec<PendingJob>,
}

fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("babeldoc-studio/state.json")
}

pub(crate) fn load() -> Result<Saved> {
    let path = path();
    if !path.exists() {
        return Ok(Saved::default());
    }
    let mut saved: Saved = serde_json::from_slice(&fs::read(path).context("无法读取应用设置")?)
        .context("应用设置格式无效")?;
    for job in &mut saved.jobs {
        if job.status == JobStatus::Running {
            job.status = JobStatus::Interrupted;
            job.message = "应用已退出，可重新选择文档翻译，已有翻译缓存会复用。".into();
        }
    }
    saved.jobs.truncate(30);
    if (!std::path::Path::new(&saved.settings.python).is_file()
        || std::path::Path::new(&saved.settings.python)
            .starts_with(std::path::Path::new(crate::model::PROJECT_ROOT).join("engine/.venv")))
        && let Some(python) = crate::model::bundled_python()
    {
        saved.settings.python = python.to_string_lossy().into_owned();
    }
    Ok(saved)
}

pub(crate) fn save(settings: Settings, jobs: Vec<Job>, queue: Vec<PendingJob>) -> Result<()> {
    let path = path();
    let parent = path.parent().context("配置目录无效")?;
    fs::create_dir_all(parent)?;
    let temp = path.with_extension("tmp");
    fs::write(
        &temp,
        serde_json::to_vec_pretty(&Saved {
            settings,
            jobs,
            queue,
        })?,
    )?;
    fs::rename(temp, path).context("无法保存应用设置")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_state_contains_no_credentials() {
        let json = serde_json::to_value(Saved::default()).expect("serializable settings");
        assert!(json["settings"].get("api_key").is_none());
    }
}
