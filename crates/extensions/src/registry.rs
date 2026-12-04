//! The market: a list of extensions that may be installed.
//!
//! A market is **one file** that says what may be installed. The file is
//! JSON, and it looks like this:
//!
//! ```json
//!
//! { "extensions": [
//!   {
//!     "id": "codeweaver.rust-tools",
//!     "publisher": "codeweaver",
//!     "name": "rust-tools",
//!     "version": "1.2.0",
//!     "displayName": "Rust Tools",
//!     "description": "A few commands for Rust projects",
//!     "downloadUrl": "https://example.org/rust-tools-1.2.0.zip",
//!     "publisherDisplayName": "CodeWeaver",
//!     "categories": ["programming"]
//!   }
//! ] }
//! ```
//!
//! The market may sit in a **file** on the disk or behind an **HTTP(S) URL**:
//! both are read the same way, and the two are told apart by the shape of the
//! source.
//!
//! Two rules matter more than the rest, and both are about a market that is
//! **not written by the person who uses the editor**:
//!
//! * **One bad entry does not spoil the market.** An entry that is missing
//!   what it needs is skipped, and the reason is said. The rest of the
//!   market is still there to be installed.
//! * **The first entry of an id is the one that counts.** A market that says
//!   the same extension twice is a market that is not sure; the first one is
//!   used and the second one is named, so that the person who wrote it can
//!   see what happened.

use std::path::Path;
use std::time::Duration;

use futures::AsyncReadExt as _;
use http_client::{AsyncBody, HttpClient as _, HttpRequestExt as _, RedirectPolicy, Request, Url};

use crate::Installed;
use crate::compat::Version;
use crate::download::install_from_url;
use crate::install::check_the_id;
use crate::store;

/// How much of an index is read at most.
///
/// An index is a list of names, not a program: eight megabytes is already far
/// more than a market needs, and the limit keeps a wrong address from
/// filling the memory of the editor.
const MAX_INDEX_BYTES: usize = 8 * 1024 * 1024;

/// One extension a market knows about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The id of the extension: `publisher.name`.
    pub id: String,
    /// Who wrote it, when the market says.
    pub publisher: Option<String>,
    /// The name inside the publisher: `rust-tools`.
    pub name: String,
    /// The version, as `major.minor.patch`.
    pub version: String,
    /// The name the person reads: `Rust Tools`.
    pub display_name: Option<String>,
    /// What it is for, when the market says.
    pub description: Option<String>,
    /// Where the package is.
    pub download_url: String,
    /// The name the person reads for the writer.
    pub publisher_display_name: Option<String>,
    /// The shelves the extension is on.
    pub categories: Vec<String>,
}

/// The extensions a market knows about, and what was wrong with the ones it
/// does not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    /// The entries that could be read.
    pub entries: Vec<Entry>,
    /// What could not be read, one line per mistake.
    pub errors: Vec<String>,
}

impl Index {
    /// The entry of that id, when the market has one.
    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }
}

/// Reads a market out of the text of a file.
///
/// A market that cannot be read at all is a market with **no entries** and
/// the reason why. A market that can be read but holds a bad entry is a
/// market with the good entries and one line per bad one.
pub fn parse(text: &str) -> Index {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => {
            return Index {
                entries: Vec::new(),
                errors: vec![format!("市场索引读不出来：{error}")],
            };
        }
    };
    let Some(object) = value.as_object() else {
        return Index {
            entries: Vec::new(),
            errors: vec!["市场索引要是一个对象：{ \"extensions\": [...] }".to_owned()],
        };
    };
    let Some(items) = object
        .get("extensions")
        .and_then(serde_json::Value::as_array)
    else {
        return Index {
            entries: Vec::new(),
            errors: vec!["市场索引的 extensions 不是一个列表".to_owned()],
        };
    };

    let mut index = Index::default();
    let mut seen: Vec<String> = Vec::new();
    for (number, item) in items.iter().enumerate() {
        let at = number + 1;
        let Some(entry) = item.as_object() else {
            index
                .errors
                .push(format!("市场索引的第 {at} 条不是一个对象"));
            continue;
        };

        // The three things that are needed: without them there is nothing to
        // install and nothing to look up.
        let id = text_of(entry, "id");
        let Some(id) = id else {
            index.errors.push(format!("市场索引的第 {at} 条没有 id"));
            continue;
        };
        if let Err(reason) = check_the_id(&id) {
            index
                .errors
                .push(format!("市场索引的第 {at} 条的 id 不能用：{reason}"));
            continue;
        }
        if seen.contains(&id) {
            index
                .errors
                .push(format!("市场索引里的扩展 {id} 写了两遍：用了第一份"));
            continue;
        }

        let version = text_of(entry, "version");
        let Some(version) = version else {
            index
                .errors
                .push(format!("市场索引的第 {at} 条没有 version"));
            continue;
        };
        if let Err(reason) = Version::parse(&version) {
            index
                .errors
                .push(format!("市场索引的第 {at} 条的 version 不对：{reason}"));
            continue;
        }

        let download_url = text_of(entry, "downloadUrl");
        let Some(download_url) = download_url else {
            index
                .errors
                .push(format!("市场索引的第 {at} 条没有 downloadUrl"));
            continue;
        };
        if !is_a_download_url(&download_url) {
            index.errors.push(format!(
                "市场索引的第 {at} 条的 downloadUrl 不是 HTTP 或 HTTPS 的地址：{download_url}"
            ));
            continue;
        }

        // The things that are nice to have: a market that leaves one out is
        // still a market, and the missing one is left empty.
        let publisher = text_of(entry, "publisher");
        let name = text_of(entry, "name").unwrap_or_else(|| the_name_of(&id));
        let display_name = text_of(entry, "displayName");
        let description = text_of(entry, "description");
        let publisher_display_name = text_of(entry, "publisherDisplayName");
        let mut categories = Vec::new();
        match entry.get("categories") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::Array(items)) => {
                for item in items {
                    match item.as_str() {
                        Some(category) if !category.trim().is_empty() => {
                            categories.push(category.to_owned());
                        }
                        _ => index.errors.push(format!(
                            "市场索引的第 {at} 条的 categories 里有一个不是名字"
                        )),
                    }
                }
            }
            Some(_) => index
                .errors
                .push(format!("市场索引的第 {at} 条的 categories 不是一个列表")),
        }

        seen.push(id.clone());
        index.entries.push(Entry {
            id,
            publisher,
            name,
            version,
            display_name,
            description,
            download_url,
            publisher_display_name,
            categories,
        });
    }
    index
}

/// The text of one field, when it is a string that says something.
fn text_of(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    object
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The name of the extension inside its publisher, taken from the id.
fn the_name_of(id: &str) -> String {
    match id.split_once('.') {
        Some((_, name)) => name.to_owned(),
        None => id.to_owned(),
    }
}

/// Whether the address is one the editor is willing to download from.
fn is_a_download_url(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
}

/// The market at `source`.
///
/// The source is a **file path** or an **HTTP(S) URL**: a source that starts
/// with `http://` or `https://` is read over the network, everything else is
/// a file on the disk.
pub fn load(source: &str) -> Result<Index, String> {
    let source = source.trim();
    if source.starts_with("http://") || source.starts_with("https://") {
        return load_from_url(source);
    }
    load_from_file(Path::new(source))
}

/// The market in the file at `path`.
pub fn load_from_file(path: &Path) -> Result<Index, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("{} 读不出来：{error}", path.display()))?;
    Ok(parse(&text))
}

/// The market at the address `url`.
pub fn load_from_url(url: &str) -> Result<Index, String> {
    let url = Url::parse(url).map_err(|error| format!("无效的市场索引地址：{error}"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("市场索引地址必须是 HTTP 或 HTTPS URL".into());
    }
    let request = Request::get(url.as_str())
        .follow_redirects(RedirectPolicy::FollowLimit(5))
        .timeout(Duration::from_secs(60))
        .body(AsyncBody::default())
        .map_err(|error| format!("无法创建市场索引请求：{error}"))?;
    let client = reqwest_client::ReqwestClient::proxy_and_user_agent(None, "CodeWeaver")
        .map_err(|_| "无法初始化市场索引客户端".to_owned())?;
    let bytes = futures::executor::block_on(async {
        let mut response = client.send(request).await.map_err(|_| "市场索引下载失败")?;
        if !response.status().is_success() {
            return Err(format!("市场索引下载失败，HTTP {}", response.status()));
        }
        let mut total = 0;
        let mut body: Vec<u8> = Vec::new();
        let mut buffer = [0; 16 * 1024];
        loop {
            let read = response
                .body_mut()
                .read(&mut buffer)
                .await
                .map_err(|error| format!("无法读取市场索引内容：{error}"))?;
            if read == 0 {
                break;
            }
            total += read;
            if total > MAX_INDEX_BYTES {
                return Err("市场索引超过 8 MiB".into());
            }
            body.extend_from_slice(&buffer[..read]);
        }
        Ok(body)
    })?;
    let text = String::from_utf8(bytes).map_err(|_| "市场索引不是 UTF-8 的文本".to_owned())?;
    Ok(parse(&text))
}

/// Installs the extension `id` of the market at `source`.
///
/// The extension is found in the market, downloaded and unpacked the way every
/// other extension is, and **the market it came from is written down** in the
/// store of the extensions — so that the person can see where an extension
/// came from.
///
/// The store is only written **after** the extension is installed: a download
/// that fails leaves nothing behind, neither an extension nor a note about
/// one that is not there.
pub fn install_from_registry(
    source: &str,
    id: &str,
    folder: &Path,
    known: &[Installed],
    store_path: &Path,
) -> Result<Installed, String> {
    let index = load(source)?;
    let Some(entry) = index.find(id) else {
        return Err(format!("市场 {source} 里没有扩展 {id}"));
    };
    let installed = install_from_url(&entry.download_url, folder, known)
        .map_err(|reason| format!("装扩展 {id} 失败：{reason}"))?;

    // The extension is there now: the market it came from is written down
    // after that, and not before, so that a failed install leaves nothing.
    let mut loaded = store::read(store_path);
    if !loaded.errors.is_empty() {
        // The file of the switches could not be read: it is written over
        // with what is there, and the mistakes that were in it are said.
        for error in &loaded.errors {
            eprintln!("{error}");
        }
    }
    loaded.store.record_source(id, source);
    store::write(store_path, &loaded.store)
        .map_err(|reason| format!("扩展 {id} 已经装好了，但它的来源记不下来：{reason}"))?;
    Ok(installed)
}
