//! 检查更新：查询 GitHub 最新稳定发行版并与当前版本比较。
//!
//! 纯网络/比较逻辑，无 UI 依赖。阻塞式（ureq），由调用方放到后台线程执行。
//! 网络不可达时返回 Err，UI 侧据此引导用户去 [`RELEASES_PAGE`] 手动下载。

use serde::Deserialize;

/// 最新版下载页（网络不可达用户的兜底跳转目标）。
pub const RELEASES_PAGE: &str = "https://github.com/humbinal/parqforge/releases/latest";

/// GitHub API：最新稳定发行版（自动排除 prerelease / draft）。
const LATEST_API: &str = "https://api.github.com/repos/humbinal/parqforge/releases/latest";

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
}

/// 一次成功查询的结果。
pub struct Latest {
    /// 版本号（已去前导 `v`），如 `0.2.0`。
    pub version: String,
    /// 该发行版页面地址（供「前往下载」跳转）。
    pub url: String,
}

/// 当前应用版本（编译期常量）。
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 阻塞查询最新稳定版；失败（含网络不可达）返回可读错误串。放到后台线程调用。
pub fn check_latest() -> Result<Latest, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(5)))
        .timeout_per_read(Some(std::time::Duration::from_secs(10)))
        .build()
        .into();
    let body = agent
        .get(LATEST_API)
        // GitHub API 要求带 User-Agent，否则 403。
        .header("User-Agent", "ParqForge-update-check")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let rel: GhRelease = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(Latest {
        version: rel.tag_name.trim_start_matches('v').to_string(),
        url: rel.html_url,
    })
}

/// `latest` 是否比 `current` 新（按 major.minor.patch 数值比较，忽略预发布后缀）。
pub fn is_newer(latest: &str, current: &str) -> bool {
    version_parts(latest) > version_parts(current)
}

/// 把版本串拆成数值段：`"1.2.3-rc.1"` → `[1, 2, 3]`（先切掉预发布/构建后缀，再按 `.` 取数值）。
fn version_parts(v: &str) -> Vec<u64> {
    let core = v.trim_start_matches('v');
    // 去掉 `-rc.1` / `+build` 之类后缀，只按 major.minor.patch 比较。
    let core = core.split(['-', '+']).next().unwrap_or(core);
    core.split('.')
        .map(|seg| {
            seg.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        // 预发布后缀被忽略：0.1.0-rc.1 视作 0.1.0。
        assert!(!is_newer("0.1.0-rc.1", "0.1.0"));
        assert!(is_newer("v0.2.0", "0.1.0"));
    }
}
