//! 大文件模式：这个编辑器对「太大的文件」怎么对待。
//!
//! 一个文件大到某个程度之后，编辑器对它做的事和平时完全不同：语言服务器
//! 接管它，会把整台机器的内存吃掉；语义分析、诊断、代码透镜要在它身上走一
//! 遍又一遍。这些开销跟文件的大小成正比，所以超大文件上第一个坏掉的一定是
//! 机器，而不是编辑器。
//!
//! 这个模块把「这个文件是不是太大了」变成一次判断。判断的结果是一个
//! [`Classification`]：普通文件，还是大文件；是大文件的话，是哪一条阈值说
//! 的话（字节数还是行数）——界面上要能说出这个原因，人才知道该等什么。
//!
//! 设计上有三件事：
//!
//! - **策略和判断分开。** [`LargeFilePolicy`] 只说阈值和开关，判断由
//!   [`classify`] 做。调用方拿到的是结论，不用在自己那里再复述一遍规则。
//! - **只依赖 std。** 这个模块不碰 winit，也不碰 wgpu，更不碰编辑器的
//!   任何一层：它是纯逻辑，可以单测。接线（打开文件时判断、起不起语言服务
//!   器、只读态、状态栏提示）是别的模块的事。
//! - **界线清楚。** 超过阈值**才**算大文件（`>`，不是 `>=`）：正好等于阈值
//!   的文件还是普通文件。某条阈值为 0 表示这条阈值不生效（不限），不是
//!   「0 字节就是大文件」。
//!
//! 用的设置名是 VS Code 的写法：
//!
//! | 设置名 | 说的是什么 | 默认 |
//! | --- | --- | --- |
//! | `files.maxMemoryForLargeFilesMB` | 文件多大算大文件（MB） | 50 |
//! | `files.maxMemoryForLargeFilesLines` | 文件多少行算大文件 | 200000 |
//! | `editor.largeFileOptimizations` | 大文件优化的总开关 | true |
//! | `editor.largeFileDisableLanguageServer` | 大文件要不要禁用语言服务器 | true |
//! | `editor.largeFileReadOnly` | 大文件要不要只读 | true |
//! | `editor.largeFileDisableHeavyFeatures` | 大文件要不要关掉语义 token、诊断、代码透镜 | true |

// 这个模块还没有接进编辑器，接线是下一轮的事；先不让编译器抱怨没人用。
#![allow(dead_code)]

use serde_json::Value;

/// 设置名：文件多大算大文件，单位是 MB。
///
/// 和 VS Code 用的是同一个名字：`files.maxMemoryForLargeFilesMB`。
pub const MAX_MEMORY_FOR_LARGE_FILES_MB: &str = "files.maxMemoryForLargeFilesMB";

/// 设置名：文件多少行算大文件。
///
/// VS Code 没有这一项（它只有内存那一项），这里是 CodeWeaver 自己加的，
/// 名字还是照 VS Code 的写法。
pub const MAX_MEMORY_FOR_LARGE_FILES_LINES: &str = "files.maxMemoryForLargeFilesLines";

/// 设置名：大文件优化的总开关。
///
/// `editor.largeFileOptimizations` 关掉之后，整个大文件模式都不生效：没有
/// 文件会被当成大文件，语言服务器照常接管，文件也照常能编辑。
pub const LARGE_FILE_OPTIMIZATIONS: &str = "editor.largeFileOptimizations";

/// 设置名：大文件要不要禁用语言服务器。
///
/// `editor.largeFileDisableLanguageServer`。
pub const LARGE_FILE_DISABLE_LANGUAGE_SERVER: &str = "editor.largeFileDisableLanguageServer";

/// 设置名：大文件要不要只读。
///
/// `editor.largeFileReadOnly`。
pub const LARGE_FILE_READ_ONLY: &str = "editor.largeFileReadOnly";

/// 设置名：大文件要不要关掉重特性（语义 token、诊断、代码透镜）。
///
/// `editor.largeFileDisableHeavyFeatures`。
pub const LARGE_FILE_DISABLE_HEAVY_FEATURES: &str = "editor.largeFileDisableHeavyFeatures";

/// 默认的字节阈值：50 MiB。
///
/// VS Code 的 `files.maxMemoryForLargeFilesMB` 默认是 4096 MB，但那是给它自
/// 己那套模型准备的：Monaco 要给整个文件建模型、算 token、做 tokenization，
/// 每一字节的代价都比这里的 Rope 大得多。这里的阈值定在 50 MiB：已经比任何
/// 人手写的源文件大出一个量级，同时「一次读进内存」的代价还压得住。
pub const DEFAULT_MAX_BYTES: u64 = 50 * 1024 * 1024;

/// 默认的行数阈值：20 万行。
///
/// 行数决定的是语言服务器要走的次数——每一行都要 parse 一遍。20 万行比语法
/// 高亮的默认上限（5 万行，见 `codeweaver_syntax` 的 `HighlightPolicy`）高四
/// 倍，所以这条阈值管的是语言服务器的开销，不是高亮。
pub const DEFAULT_MAX_LINES: usize = 200_000;

/// 这个编辑器对太大的文件怎么对待。
///
/// 阈值说「多大算大」，开关说「大文件上要关掉什么」。判断是
/// [`classify`] 的事，这个结构只负责被问。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LargeFilePolicy {
    /// 超过这个字节数就算大文件。
    ///
    /// 为 0 表示这条阈值不生效（不限）。
    pub max_bytes: u64,
    /// 超过这个行数也算大文件。
    ///
    /// 为 0 表示这条阈值不生效（不限）。
    pub max_lines: usize,
    /// 大文件要不要禁用语言服务器。
    ///
    /// 禁掉之后语言服务器不接管这个文件，也不做语义分析、诊断、代码透镜。
    pub disable_language_server: bool,
    /// 大文件要不要只读。
    ///
    /// 只读的文件打不开来改，界面上要说出「文件太大，无法编辑」。
    pub read_only: bool,
    /// 大文件要不要关掉重特性：语义 token、诊断、代码透镜。
    ///
    /// 这些是 VS Code 的 `editor.largeFileOptimizations` 管的那些事；这里把
    /// 总开关和这一项拆成了两个开关，好让「不接管但还能编辑」这种搭配说得
    /// 清楚。
    pub disable_heavy_features: bool,
}

impl Default for LargeFilePolicy {
    /// 默认的策略。
    ///
    /// 阈值是 [`DEFAULT_MAX_BYTES`]（50 MiB）和 [`DEFAULT_MAX_LINES`]（20 万
    /// 行），三个开关都是开的：大文件不接管、不编辑、不做重分析。
    fn default() -> Self {
        LargeFilePolicy {
            max_bytes: DEFAULT_MAX_BYTES,
            max_lines: DEFAULT_MAX_LINES,
            disable_language_server: true,
            read_only: true,
            disable_heavy_features: true,
        }
    }
}

impl LargeFilePolicy {
    /// 从设置值构造策略。
    ///
    /// 每个参数是设置里的一个值，`None` 是「设置里没有这一项」，就用默认值。
    ///
    /// - `max_memory_mb`：`files.maxMemoryForLargeFilesMB`，单位 MB。
    /// - `max_lines`：`files.maxMemoryForLargeFilesLines`。
    /// - `large_file_optimizations`：`editor.largeFileOptimizations`，大文件
    ///   优化的**总开关**。关掉之后整个大文件模式都不生效：两条阈值都变成
    ///   「不限」，没有文件会被当成大文件。
    /// - `disable_language_server`：`editor.largeFileDisableLanguageServer`。
    /// - `read_only`：`editor.largeFileReadOnly`。
    /// - `disable_heavy_features`：`editor.largeFileDisableHeavyFeatures`。
    pub fn from_settings(
        max_memory_mb: Option<u64>,
        max_lines: Option<usize>,
        large_file_optimizations: Option<bool>,
        disable_language_server: Option<bool>,
        read_only: Option<bool>,
        disable_heavy_features: Option<bool>,
    ) -> Self {
        let default = LargeFilePolicy::default();
        let mut policy = LargeFilePolicy {
            max_bytes: max_memory_mb
                .map(|mb| mb.saturating_mul(1024 * 1024))
                .unwrap_or(default.max_bytes),
            max_lines: max_lines.unwrap_or(default.max_lines),
            disable_language_server: disable_language_server
                .unwrap_or(default.disable_language_server),
            read_only: read_only.unwrap_or(default.read_only),
            disable_heavy_features: disable_heavy_features
                .unwrap_or(default.disable_heavy_features),
        };
        if !large_file_optimizations.unwrap_or(true) {
            // 总开关关掉：两条阈值都不生效，没有文件会被当成大文件。
            policy.max_bytes = 0;
            policy.max_lines = 0;
        }
        policy
    }

    /// 从一整份设置里构造策略。
    ///
    /// 设置名是上面那几个；缺哪一项用哪一项的默认值，类型不对（写了字符串、
    /// 写了负数）也用默认值——一份写坏了的设置不该把编辑器带下去。
    pub fn from_json(settings: &Value) -> Self {
        let number = |name: &str| settings.get(name).and_then(Value::as_u64);
        let flag = |name: &str| settings.get(name).and_then(Value::as_bool);
        LargeFilePolicy::from_settings(
            number(MAX_MEMORY_FOR_LARGE_FILES_MB),
            number(MAX_MEMORY_FOR_LARGE_FILES_LINES).and_then(|lines| usize::try_from(lines).ok()),
            flag(LARGE_FILE_OPTIMIZATIONS),
            flag(LARGE_FILE_DISABLE_LANGUAGE_SERVER),
            flag(LARGE_FILE_READ_ONLY),
            flag(LARGE_FILE_DISABLE_HEAVY_FEATURES),
        )
    }

    /// 大文件模式在不在生效。
    ///
    /// 两条阈值都是 0 的时候不生效：没有文件会被当成大文件。
    pub fn enabled(&self) -> bool {
        self.max_bytes > 0 || self.max_lines > 0
    }

    /// 这个文件按这条策略算不算大文件。
    pub fn classify(&self, size: FileSize) -> Classification {
        classify(size, self)
    }

    /// 这个文件（字节数和行数都知道）按这条策略算不算大文件。
    pub fn classify_file(&self, bytes: u64, lines: usize) -> Classification {
        classify_file(bytes, lines, self)
    }

    /// 这个文件要不要让语言服务器接管。
    ///
    /// 普通文件照常接管；大文件看 `disable_language_server`。
    pub fn allows_language_server(&self, classification: &Classification) -> bool {
        disabled_features(classification, self).language_server
    }

    /// 这个文件是不是只读。
    ///
    /// 普通文件不是；大文件看 `read_only`。
    pub fn is_read_only(&self, classification: &Classification) -> bool {
        !disabled_features(classification, self).editing
    }

    /// 这个文件上还有哪些能力能用。
    pub fn disabled_features(&self, classification: &Classification) -> DisabledFeatures {
        disabled_features(classification, self)
    }
}

/// 一个文件的规模：按字节数，或者按行数。
///
/// 两个数都知道的时候用 [`classify_file`]，它能说出两条阈值都命中了。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSize {
    /// 文件有多少字节。
    Bytes(u64),
    /// 文件有多少行。
    Lines(usize),
}

/// 一个文件为什么被当成大文件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LargeFileReason {
    /// 字节数超了。
    Bytes {
        /// 文件有多少字节。
        bytes: u64,
        /// 阈值是多少字节。
        limit: u64,
    },
    /// 行数超了。
    Lines {
        /// 文件有多少行。
        lines: usize,
        /// 阈值是多少行。
        limit: usize,
    },
    /// 两条阈值都超了。
    Both {
        /// 文件有多少字节。
        bytes: u64,
        /// 字节的阈值。
        byte_limit: u64,
        /// 文件有多少行。
        lines: usize,
        /// 行数的阈值。
        line_limit: usize,
    },
}

/// 一个文件是普通文件还是大文件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classification {
    /// 普通文件：什么都不用关。
    Normal,
    /// 大文件：带它命中的是哪一条阈值。
    Large {
        /// 是哪一条阈值说了算。
        reason: LargeFileReason,
    },
}

impl Classification {
    /// 这是不是一个大文件。
    pub fn is_large(&self) -> bool {
        matches!(self, Classification::Large { .. })
    }

    /// 这是不是普通文件。
    pub fn is_normal(&self) -> bool {
        matches!(self, Classification::Normal)
    }

    /// 命中的是哪一条阈值。
    ///
    /// 普通文件没有原因，返回 `None`。
    pub fn reason(&self) -> Option<LargeFileReason> {
        match self {
            Classification::Normal => None,
            Classification::Large { reason } => Some(*reason),
        }
    }
}

/// 判断一个文件按这条策略算不算大文件。
///
/// 规则：
///
/// - **超过**阈值才算大文件（`>`）：正好等于阈值的文件还是普通文件。
/// - 阈值为 0 的那一条不生效（不限）。
/// - 大文件模式整个不生效时（两条阈值都是 0），没有文件是大文件。
pub fn classify(size: FileSize, policy: &LargeFilePolicy) -> Classification {
    match size {
        FileSize::Bytes(bytes) => {
            if policy.max_bytes > 0 && bytes > policy.max_bytes {
                Classification::Large {
                    reason: LargeFileReason::Bytes {
                        bytes,
                        limit: policy.max_bytes,
                    },
                }
            } else {
                Classification::Normal
            }
        }
        FileSize::Lines(lines) => {
            if policy.max_lines > 0 && lines > policy.max_lines {
                Classification::Large {
                    reason: LargeFileReason::Lines {
                        lines,
                        limit: policy.max_lines,
                    },
                }
            } else {
                Classification::Normal
            }
        }
    }
}

/// 判断一个文件（字节数和行数都知道）按这条策略算不算大文件。
///
/// 和 [`classify`] 一样的规则，只是两个数一起看：两条阈值都命中的时候，
/// 原因是 [`LargeFileReason::Both`]。
pub fn classify_file(bytes: u64, lines: usize, policy: &LargeFilePolicy) -> Classification {
    if !policy.enabled() {
        return Classification::Normal;
    }
    let over_bytes = policy.max_bytes > 0 && bytes > policy.max_bytes;
    let over_lines = policy.max_lines > 0 && lines > policy.max_lines;
    match (over_bytes, over_lines) {
        (false, false) => Classification::Normal,
        (true, false) => Classification::Large {
            reason: LargeFileReason::Bytes {
                bytes,
                limit: policy.max_bytes,
            },
        },
        (false, true) => Classification::Large {
            reason: LargeFileReason::Lines {
                lines,
                limit: policy.max_lines,
            },
        },
        (true, true) => Classification::Large {
            reason: LargeFileReason::Both {
                bytes,
                byte_limit: policy.max_bytes,
                lines,
                line_limit: policy.max_lines,
            },
        },
    }
}

/// 大文件模式下，各个能力还剩下多少。
///
/// 名字叫 `DisabledFeatures`，字段说的却是「还能不能用」：字段为 `true` 表
/// 示该能力**仍然可用**，为 `false` 表示它已经被关掉。接线的时候只问一句
/// 「这个文件能不能编辑」「要不要起语言服务器」，不用再复述策略。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisabledFeatures {
    /// 语言服务器还能不能接管这个文件。
    pub language_server: bool,
    /// 语义 token 还能不能用。
    pub semantic_tokens: bool,
    /// 诊断还能不能用。
    pub diagnostics: bool,
    /// 代码透镜还能不能用。
    pub code_lens: bool,
    /// 这个文件还能不能编辑（只读时为 `false`）。
    pub editing: bool,
}

/// 这个文件上还有哪些能力能用。
///
/// 普通文件：什么都是可用的。大文件：语言服务器看 `disable_language_server`，
/// 语义 token、诊断、代码透镜看 `disable_heavy_features`，编辑看
/// `read_only`。
pub fn disabled_features(
    classification: &Classification,
    policy: &LargeFilePolicy,
) -> DisabledFeatures {
    if classification.is_normal() {
        return DisabledFeatures {
            language_server: true,
            semantic_tokens: true,
            diagnostics: true,
            code_lens: true,
            editing: true,
        };
    }
    DisabledFeatures {
        language_server: !policy.disable_language_server,
        semantic_tokens: !policy.disable_heavy_features,
        diagnostics: !policy.disable_heavy_features,
        code_lens: !policy.disable_heavy_features,
        editing: !policy.read_only,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一份普通的策略：两条阈值都很小，方便试。
    fn a_policy() -> LargeFilePolicy {
        LargeFilePolicy {
            max_bytes: 100,
            max_lines: 10,
            disable_language_server: true,
            read_only: true,
            disable_heavy_features: true,
        }
    }

    #[test]
    fn a_small_file_is_an_ordinary_one_and_nothing_is_turned_off() {
        let policy = a_policy();
        let classification = classify(FileSize::Bytes(10), &policy);
        assert!(classification.is_normal());
        assert!(classification.reason().is_none());
        let features = disabled_features(&classification, &policy);
        assert!(features.language_server);
        assert!(features.semantic_tokens);
        assert!(features.diagnostics);
        assert!(features.code_lens);
        assert!(features.editing);
        assert!(policy.allows_language_server(&classification));
        assert!(!policy.is_read_only(&classification));
    }

    #[test]
    fn a_file_that_is_too_big_says_that_the_bytes_are_the_reason() {
        let policy = a_policy();
        let classification = classify(FileSize::Bytes(101), &policy);
        assert!(classification.is_large());
        assert_eq!(
            classification.reason(),
            Some(LargeFileReason::Bytes {
                bytes: 101,
                limit: 100
            })
        );
    }

    #[test]
    fn a_file_with_too_many_lines_says_that_the_lines_are_the_reason() {
        let policy = a_policy();
        let classification = classify(FileSize::Lines(11), &policy);
        assert!(classification.is_large());
        assert_eq!(
            classification.reason(),
            Some(LargeFileReason::Lines {
                lines: 11,
                limit: 10
            })
        );
    }

    #[test]
    fn a_file_that_is_exactly_at_the_limit_is_still_an_ordinary_one() {
        let policy = a_policy();
        assert!(classify(FileSize::Bytes(100), &policy).is_normal());
        assert!(classify(FileSize::Lines(10), &policy).is_normal());
        assert!(classify(FileSize::Bytes(101), &policy).is_large());
        assert!(classify(FileSize::Lines(11), &policy).is_large());
    }

    #[test]
    fn a_limit_of_zero_does_not_make_every_file_a_large_one() {
        let mut policy = a_policy();
        policy.max_bytes = 0;
        policy.max_lines = 0;
        assert!(classify(FileSize::Bytes(0), &policy).is_normal());
        assert!(classify(FileSize::Bytes(1), &policy).is_normal());
        assert!(classify(FileSize::Lines(0), &policy).is_normal());
        assert!(classify(FileSize::Lines(1), &policy).is_normal());
        assert!(!policy.enabled());
    }

    #[test]
    fn a_limit_of_zero_leaves_the_other_limit_alone() {
        let mut policy = a_policy();
        policy.max_bytes = 0;
        assert!(classify(FileSize::Bytes(1_000_000), &policy).is_normal());
        assert!(classify(FileSize::Lines(11), &policy).is_large());
    }

    #[test]
    fn a_file_that_is_read_only_cannot_be_edited() {
        let policy = a_policy();
        let classification = classify(FileSize::Bytes(101), &policy);
        assert!(!disabled_features(&classification, &policy).editing);
        assert!(policy.is_read_only(&classification));

        let mut editable = policy;
        editable.read_only = false;
        assert!(disabled_features(&classification, &editable).editing);
        assert!(!editable.is_read_only(&classification));
    }

    #[test]
    fn the_language_server_is_turned_off_when_the_policy_says_so() {
        let policy = a_policy();
        let classification = classify(FileSize::Bytes(101), &policy);
        assert!(!disabled_features(&classification, &policy).language_server);
        assert!(!policy.allows_language_server(&classification));

        let mut with_server = policy;
        with_server.disable_language_server = false;
        assert!(disabled_features(&classification, &with_server).language_server);
        assert!(with_server.allows_language_server(&classification));
    }

    #[test]
    fn the_heavy_features_are_turned_off_together() {
        let policy = a_policy();
        let classification = classify(FileSize::Bytes(101), &policy);
        let features = disabled_features(&classification, &policy);
        assert!(!features.semantic_tokens);
        assert!(!features.diagnostics);
        assert!(!features.code_lens);

        let mut light = policy;
        light.disable_heavy_features = false;
        let features = disabled_features(&classification, &light);
        assert!(features.semantic_tokens);
        assert!(features.diagnostics);
        assert!(features.code_lens);
    }

    #[test]
    fn a_file_that_is_too_big_in_both_ways_says_both_reasons() {
        let policy = a_policy();
        let classification = classify_file(101, 11, &policy);
        assert_eq!(
            classification.reason(),
            Some(LargeFileReason::Both {
                bytes: 101,
                byte_limit: 100,
                lines: 11,
                line_limit: 10,
            })
        );
    }

    #[test]
    fn the_defaults_are_the_ones_that_were_chosen_on_purpose() {
        let policy = LargeFilePolicy::default();
        assert_eq!(policy.max_bytes, 52_428_800);
        assert_eq!(policy.max_lines, 200_000);
        assert!(policy.disable_language_server);
        assert!(policy.read_only);
        assert!(policy.disable_heavy_features);
        assert_eq!(policy.max_bytes, DEFAULT_MAX_BYTES);
        assert_eq!(policy.max_lines, DEFAULT_MAX_LINES);
    }

    #[test]
    fn settings_that_are_not_there_fall_back_to_the_defaults() {
        let policy = LargeFilePolicy::from_settings(None, None, None, None, None, None);
        let default = LargeFilePolicy::default();
        assert_eq!(policy, default);
    }

    #[test]
    fn the_settings_that_are_there_are_used() {
        let policy = LargeFilePolicy::from_settings(
            Some(2),
            Some(30),
            Some(true),
            Some(false),
            Some(false),
            Some(false),
        );
        assert_eq!(policy.max_bytes, 2 * 1024 * 1024);
        assert_eq!(policy.max_lines, 30);
        assert!(!policy.disable_language_server);
        assert!(!policy.read_only);
        assert!(!policy.disable_heavy_features);
    }

    #[test]
    fn the_switch_of_the_large_file_optimizations_turns_the_whole_mode_off() {
        let policy =
            LargeFilePolicy::from_settings(Some(2), Some(30), Some(false), None, None, None);
        assert!(!policy.enabled());
        assert!(classify(FileSize::Bytes(1024 * 1024 * 1024), &policy).is_normal());
        assert!(classify(FileSize::Lines(1_000_000), &policy).is_normal());
    }

    #[test]
    fn settings_that_are_written_wrongly_fall_back_to_the_defaults() {
        let settings = serde_json::json!({
            "files.maxMemoryForLargeFilesMB": "很大",
            "files.maxMemoryForLargeFilesLines": -1,
            "editor.largeFileOptimizations": "yes",
            "editor.largeFileDisableLanguageServer": 1,
        });
        let policy = LargeFilePolicy::from_json(&settings);
        let default = LargeFilePolicy::default();
        assert_eq!(policy, default);
    }

    #[test]
    fn the_settings_that_are_written_rightly_are_read_from_the_json() {
        let settings = serde_json::json!({
            "files.maxMemoryForLargeFilesMB": 4,
            "files.maxMemoryForLargeFilesLines": 500,
            "editor.largeFileOptimizations": true,
            "editor.largeFileDisableLanguageServer": false,
            "editor.largeFileReadOnly": false,
            "editor.largeFileDisableHeavyFeatures": false,
        });
        let policy = LargeFilePolicy::from_json(&settings);
        assert_eq!(policy.max_bytes, 4 * 1024 * 1024);
        assert_eq!(policy.max_lines, 500);
        assert!(!policy.disable_language_server);
        assert!(!policy.read_only);
        assert!(!policy.disable_heavy_features);
    }
}
