use serde::{Deserialize, Serialize};

use crate::{
    access::{AccessRule, CollectionAccess},
    hooks::HookConfig,
    plugin::Plugin,
};

/// 字段类型。对应规划文档 04 的 Field 类型系统。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Text,
    Textarea,
    Number,
    Boolean,
    Date,
    Select,
    RichText,
    Relationship,
    Json,
    Group,
    Upload,
    Array,
    /// 区块式内容：可重复、可排序的区块数组，用于企业官网页面正文。
    Blocks,
}

/// 可复用的区块定义：slug 唯一，fields 描述该区块可编辑的字段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockDefinition {
    pub slug: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub fields: Vec<Field>,
}

impl BlockDefinition {
    pub fn new(slug: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            label: None,
            icon: None,
            fields: Vec::new(),
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub field_type: FieldType,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub unique: bool,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub relation: Option<String>,
    /// Blocks 字段允许的区块 slug；空表示允许全部。
    #[serde(default)]
    pub allowed_blocks: Vec<String>,
    /// 私有字段：任何 REST 响应都不序列化（如 password_hash）。
    #[serde(default)]
    pub private: bool,
    /// 字段级读取权限；None 表示不额外限制。
    #[serde(default)]
    pub read_access: Option<AccessRule>,
    /// 字段级写入权限；None 表示不额外限制。
    #[serde(default)]
    pub write_access: Option<AccessRule>,
    /// Array / Group 的子字段定义，Admin 据此生成结构化表单。
    #[serde(default)]
    pub sub_fields: Vec<Field>,
}

impl Field {
    pub fn new(name: impl Into<String>, field_type: FieldType) -> Self {
        Self {
            name: name.into(),
            field_type,
            label: None,
            required: false,
            unique: false,
            options: Vec::new(),
            relation: None,
            allowed_blocks: Vec::new(),
            private: false,
            read_access: None,
            write_access: None,
            sub_fields: Vec::new(),
        }
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn unique(mut self) -> Self {
        self.unique = true;
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn options(mut self, options: Vec<String>) -> Self {
        self.options = options;
        self
    }

    pub fn relation(mut self, slug: impl Into<String>) -> Self {
        self.relation = Some(slug.into());
        self
    }

    pub fn blocks(mut self, slugs: Vec<String>) -> Self {
        self.allowed_blocks = slugs;
        self
    }

    pub fn sub_fields(mut self, fields: Vec<Field>) -> Self {
        self.sub_fields = fields;
        self
    }

    pub fn sub_field(mut self, field: Field) -> Self {
        self.sub_fields.push(field);
        self
    }

    pub fn private(mut self) -> Self {
        self.private = true;
        self
    }

    pub fn read_access(mut self, rule: AccessRule) -> Self {
        self.read_access = Some(rule);
        self
    }

    pub fn write_access(mut self, rule: AccessRule) -> Self {
        self.write_access = Some(rule);
        self
    }
}

/// 上传配置。storage 为本地目录；mime_types 按前缀匹配。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UploadConfig {
    pub storage: String,
    #[serde(default)]
    pub mime_types: Vec<String>,
    #[serde(default = "default_max_size")]
    pub max_size: usize,
}

fn default_max_size() -> usize {
    100 * 1024 * 1024
}

impl Default for UploadConfig {
    fn default() -> Self {
        Self {
            storage: "./uploads".to_string(),
            mime_types: vec!["image/".to_string(), "video/".to_string()],
            max_size: default_max_size(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub slug: String,
    #[serde(default)]
    pub label: Option<String>,
    pub fields: Vec<Field>,
    #[serde(default = "default_true")]
    pub timestamps: bool,
    #[serde(default)]
    pub use_as_title: Option<String>,
    /// 是否为认证集合（用户表）。
    #[serde(default)]
    pub auth: bool,
    #[serde(default)]
    pub access: CollectionAccess,
    /// Hook 不可序列化，仅存在于进程内配置中。
    #[serde(skip)]
    pub hooks: HookConfig,
    #[serde(default)]
    pub upload: Option<UploadConfig>,
}

fn default_true() -> bool {
    true
}

impl Collection {
    pub fn new(slug: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            label: None,
            fields: Vec::new(),
            timestamps: true,
            use_as_title: None,
            auth: false,
            access: CollectionAccess::default(),
            hooks: HookConfig::default(),
            upload: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }

    pub fn use_as_title(mut self, name: impl Into<String>) -> Self {
        self.use_as_title = Some(name.into());
        self
    }

    pub fn auth(mut self) -> Self {
        self.auth = true;
        self
    }

    pub fn access(mut self, access: CollectionAccess) -> Self {
        self.access = access;
        self
    }

    pub fn hooks(mut self, hooks: HookConfig) -> Self {
        self.hooks = hooks;
        self
    }

    pub fn upload(mut self, upload: UploadConfig) -> Self {
        self.upload = Some(upload);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Global {
    pub slug: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// 单例读写权限；默认公开读、仅 admin 可写。
    #[serde(default = "default_global_access")]
    pub access: CollectionAccess,
}

fn default_global_access() -> CollectionAccess {
    CollectionAccess::new()
        .read(AccessRule::Anyone)
        .update(AccessRule::HasRole(vec!["admin".to_string()]))
}

impl Global {
    pub fn new(slug: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            label: None,
            fields: Vec::new(),
            access: default_global_access(),
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }

    pub fn access(mut self, access: CollectionAccess) -> Self {
        self.access = access;
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub collections: Vec<Collection>,
    #[serde(default)]
    pub globals: Vec<Global>,
    /// 全局可复用区块定义，供 Blocks 字段引用。
    #[serde(default)]
    pub blocks: Vec<BlockDefinition>,
    /// 显式启用的可选插件；默认为空，核心不内置任何可选能力。
    #[serde(default)]
    pub plugins: Vec<Plugin>,
}

impl Config {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn collection(mut self, collection: Collection) -> Self {
        self.collections.push(collection);
        self
    }

    pub fn global(mut self, global: Global) -> Self {
        self.globals.push(global);
        self
    }

    pub fn block(mut self, block: BlockDefinition) -> Self {
        self.blocks.push(block);
        self
    }

    pub fn plugin(mut self, plugin: Plugin) -> Self {
        self.plugins.push(plugin);
        self
    }

    pub fn has_plugin(&self, slug: &str) -> bool {
        self.plugins.iter().any(|plugin| plugin.slug == slug)
    }

    /// 把已启用插件的贡献合并进配置；调用后才能做 schema 校验与启动。
    pub fn apply_plugins(&mut self) {
        for index in 0..self.plugins.len() {
            self.plugins[index].clone().apply(self);
        }
    }

    /// 用 cms.toml [upload].dir 覆盖所有上传字段的 storage。
    /// 让运行配置真正生效，避免 AI 改了 CMS_UPLOAD_DIR 却无效果。
    pub fn override_upload_dir(&mut self, dir: &str) {
        for collection in &mut self.collections {
            if let Some(upload) = &mut collection.upload {
                upload.storage = dir.to_string();
            }
        }
    }
}
