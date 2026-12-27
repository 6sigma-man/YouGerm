// 主题自定义背景图存取（配置页「上传背景图/取消自定义」）。
// 落点：`voice_data/theme_bg/<theme_id>.<ext>`（复用 voices 全项目统一落点，不污染随包资源、不落 C 盘）；
// 定位不到项目根时回落 app_data_dir。每主题各存各的；某主题有图则前端隐藏其默认装饰层。
// 无新增 Tauri 插件/权限：前端 <input type=file> FileReader → base64 传入，读取复用 base64 返回。

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::voices::{b64, b64_decode, voice_data_dir};

/// 合法主题 id 白名单（对齐 themeConfigs.ts THEME_IDS，含 whale——允许永久/自定义图）。
const THEME_IDS: [&str; 8] = ["whale", "fish", "moon", "castle", "wind", "name", "dream", "spider"];
/// 支持并落地的图片扩展名白名单（防目录穿越）。
const IMG_EXTS: [&str; 6] = ["webp", "png", "jpg", "jpeg", "gif", "bmp"];
/// 单图大小上限（~4MB，base64 解码后字节数）。
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// 背景图目录：`voice_data/theme_bg`；回落 app_data_dir/theme_bg。
fn theme_bg_dir(app: &AppHandle) -> Option<PathBuf> {
    if let Some(d) = voice_data_dir() {
        return Some(d.join("theme_bg"));
    }
    app.path().app_data_dir().ok().map(|d| d.join("theme_bg"))
}

/// 主题图片扩展名 → MIME。
fn mime_of_img(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "image/jpeg", // jpg / jpeg
    }
}

/// 找某主题已存背景图（多扩展名探测），返回其路径。
fn find_bg(dir: &Path, theme_id: &str) -> Option<PathBuf> {
    IMG_EXTS
        .iter()
        .map(|e| dir.join(format!("{theme_id}.{e}")))
        .find(|p| p.is_file())
}

/// 一段背景图（base64 载荷,前端转 data URL 显示）。
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeBg {
    pub mime: String,
    pub data: String,
}

fn check_theme_id(theme_id: &str) -> Result<(), String> {
    if THEME_IDS.contains(&theme_id) {
        Ok(())
    } else {
        Err(format!("非法主题 id: {theme_id}"))
    }
}

/// 保存/替换某主题自定义背景图：解码 base64 → 删同主题旧扩展名 → 写 `<dir>/<theme_id>.<ext>`。
#[tauri::command]
pub fn save_theme_custom_bg(
    app: AppHandle,
    theme_id: String,
    data_b64: String,
    ext: String,
) -> Result<(), String> {
    check_theme_id(&theme_id)?;
    let ext = ext.to_ascii_lowercase();
    if !IMG_EXTS.contains(&ext.as_str()) {
        return Err(format!("不支持的图片格式: {ext}"));
    }
    let bytes = b64_decode(&data_b64).map_err(|e| format!("base64 解码失败: {e}"))?;
    if bytes.is_empty() {
        return Err("图片数据为空".to_string());
    }
    if bytes.len() > MAX_BYTES {
        return Err("图片过大（上限 4MB）".to_string());
    }
    let dir = theme_bg_dir(&app).ok_or("无法定位背景图目录")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败: {e}"))?;
    // 先删同主题旧扩展名文件（保证每主题仅一张）
    for old in IMG_EXTS.iter() {
        let p = dir.join(format!("{theme_id}.{old}"));
        if p.is_file() {
            let _ = std::fs::remove_file(&p);
        }
    }
    std::fs::write(dir.join(format!("{theme_id}.{ext}")), &bytes).map_err(|e| format!("写入失败: {e}"))?;
    Ok(())
}

/// 读取某主题自定义背景图（base64）；无则 None（前端据此显示默认装饰）。
#[tauri::command]
pub fn get_theme_custom_bg(app: AppHandle, theme_id: String) -> Result<Option<ThemeBg>, String> {
    check_theme_id(&theme_id)?;
    let Some(dir) = theme_bg_dir(&app) else {
        return Ok(None);
    };
    let Some(path) = find_bg(&dir, &theme_id) else {
        return Ok(None);
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("读取失败: {e}"))?;
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("jpeg")
        .to_ascii_lowercase();
    Ok(Some(ThemeBg {
        mime: mime_of_img(&ext).to_string(),
        data: b64(&bytes),
    }))
}

/// 删除某主题自定义背景图（恢复默认装饰）。
#[tauri::command]
pub fn delete_theme_custom_bg(app: AppHandle, theme_id: String) -> Result<(), String> {
    check_theme_id(&theme_id)?;
    let Some(dir) = theme_bg_dir(&app) else {
        return Ok(());
    };
    for e in IMG_EXTS.iter() {
        let p = dir.join(format!("{theme_id}.{e}"));
        if p.is_file() {
            std::fs::remove_file(&p).map_err(|err| format!("删除失败: {err}"))?;
        }
    }
    Ok(())
}
