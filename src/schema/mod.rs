use std::collections::HashSet;

use crate::config::{Config, Field, FieldType};

/// 配置校验结果：收集全部错误，一次性返回，方便配置调试。
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationError {
    pub path: String,
    pub message: String,
}

/// 校验配置合法性。对应规划文档 04「配置校验」章节：
/// - slug 唯一性 + URL 友好
/// - 字段 name 在集合内唯一
/// - Relationship 指向的 Collection 存在
/// - Select 必须有 options
pub fn validate(config: &Config) -> Vec<ValidationError> {
    let mut errors = Vec::new();

    let mut slugs: HashSet<&str> = HashSet::new();
    for collection in &config.collections {
        validate_slug(&collection.slug, "collection", &mut errors, &mut slugs);
        validate_fields(&collection.slug, &collection.fields, &mut errors);

        // use_as_title 必须指向本集合中存在的字段
        if let Some(title) = &collection.use_as_title
            && !collection.fields.iter().any(|f| &f.name == title)
        {
            errors.push(ValidationError {
                path: format!("collection.{}", collection.slug),
                message: format!("use_as_title '{}' 指向不存在的字段", title),
            });
        }
    }

    let mut global_slugs: HashSet<&str> = HashSet::new();
    for global in &config.globals {
        validate_slug(&global.slug, "global", &mut errors, &mut global_slugs);
        validate_fields(&global.slug, &global.fields, &mut errors);
    }

    // Collection 与 Global 共用命名空间，slug 不能跨类型冲突
    for global in &config.globals {
        if slugs.contains(global.slug.as_str()) {
            errors.push(ValidationError {
                path: format!("global.{}", global.slug),
                message: format!("slug '{}' 与 collection 冲突", global.slug),
            });
        }
    }

    // 区块定义：slug 唯一，字段合法。区块 slug 仅作为 blockType 标识，
    // 不进入 URL，因此允许驼峰命名（与 Payload 的 block slug 保持一致）。
    let mut block_slugs: HashSet<&str> = HashSet::new();
    for block in &config.blocks {
        validate_block_slug(&block.slug, &mut errors, &mut block_slugs);
        validate_fields(&format!("block.{}", block.slug), &block.fields, &mut errors);
    }
    let known_blocks: HashSet<&str> = config.blocks.iter().map(|b| b.slug.as_str()).collect();

    // Blocks 字段的 allowed_blocks 必须指向已定义区块。
    for collection in &config.collections {
        validate_block_refs(&collection.slug, &collection.fields, &known_blocks, &mut errors);
    }
    for global in &config.globals {
        validate_block_refs(&global.slug, &global.fields, &known_blocks, &mut errors);
    }

    let known: HashSet<&str> = config.collections.iter().map(|c| c.slug.as_str()).collect();
    for collection in &config.collections {
        validate_relations(&collection.slug, &collection.fields, &known, &mut errors);
    }
    for global in &config.globals {
        validate_relations(&global.slug, &global.fields, &known, &mut errors);
    }
    for block in &config.blocks {
        validate_relations(
            &format!("block.{}", block.slug),
            &block.fields,
            &known,
            &mut errors,
        );
    }

    errors
}

fn validate_slug<'a>(
    slug: &'a str,
    kind: &str,
    errors: &mut Vec<ValidationError>,
    seen: &mut HashSet<&'a str>,
) {
    let path = format!("{}.{}", kind, if slug.is_empty() { "<empty>" } else { slug });

    if slug.is_empty() {
        errors.push(ValidationError {
            path,
            message: format!("{} slug 不能为空", kind),
        });
        return;
    }

    let valid = slug
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if !valid {
        errors.push(ValidationError {
            path: path.clone(),
            message: "slug 只能包含小写字母、数字、下划线和连字符".to_string(),
        });
    }

    if !seen.insert(slug) {
        errors.push(ValidationError {
            path,
            message: format!("{} slug '{}' 重复", kind, slug),
        });
    }
}

/// 区块 slug 校验：允许字母、数字、下划线、连字符，且必须以字母开头。
fn validate_block_slug<'a>(
    slug: &'a str,
    errors: &mut Vec<ValidationError>,
    seen: &mut HashSet<&'a str>,
) {
    let path = format!("block.{}", if slug.is_empty() { "<empty>" } else { slug });
    if slug.is_empty() {
        errors.push(ValidationError {
            path,
            message: "block slug 不能为空".to_string(),
        });
        return;
    }
    let valid = slug
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        errors.push(ValidationError {
            path: path.clone(),
            message: "区块 slug 必须以字母开头，且只包含字母、数字、下划线和连字符".to_string(),
        });
    }
    if !seen.insert(slug) {
        errors.push(ValidationError {
            path,
            message: format!("block slug '{}' 重复", slug),
        });
    }
}

fn validate_relations(
    owner: &str,
    fields: &[Field],
    known: &HashSet<&str>,
    errors: &mut Vec<ValidationError>,
) {
    for field in fields {
        if !field.sub_fields.is_empty() {
            validate_relations(
                &format!("{}.{}", owner, field.name),
                &field.sub_fields,
                known,
                errors,
            );
        }
        if field.field_type != FieldType::Relationship && field.field_type != FieldType::Upload {
            continue;
        }
        let path = format!("{}.{}", owner, field.name);
        match &field.relation {
            Some(relation) if relation.is_empty() => errors.push(ValidationError {
                path,
                message: "relation 不能为空字符串".to_string(),
            }),
            Some(relation) if !known.contains(relation.as_str()) => errors.push(ValidationError {
                path,
                message: format!("relation 指向不存在的 collection '{}'", relation),
            }),
            None => errors.push(ValidationError {
                path,
                message: "Relationship/Upload 字段必须指定 relation".to_string(),
            }),
            _ => {}
        }
    }
}

fn validate_block_refs(
    owner: &str,
    fields: &[Field],
    known_blocks: &HashSet<&str>,
    errors: &mut Vec<ValidationError>,
) {
    for field in fields {
        if !field.sub_fields.is_empty() {
            validate_block_refs(
                &format!("{}.{}", owner, field.name),
                &field.sub_fields,
                known_blocks,
                errors,
            );
        }
        if field.field_type != FieldType::Blocks {
            continue;
        }
        for slug in &field.allowed_blocks {
            if !known_blocks.contains(slug.as_str()) {
                errors.push(ValidationError {
                    path: format!("{}.{}", owner, field.name),
                    message: format!("allowed_blocks 指向不存在的区块 '{}'", slug),
                });
            }
        }
    }
}

fn validate_fields(owner: &str, fields: &[Field], errors: &mut Vec<ValidationError>) {
    let mut names: HashSet<&str> = HashSet::new();
    for field in fields {
        let path = format!("{}.{}", owner, field.name);

        if field.name.is_empty() {
            errors.push(ValidationError {
                path,
                message: "字段名不能为空".to_string(),
            });
            continue;
        }

        if !names.insert(&field.name) {
            errors.push(ValidationError {
                path: path.clone(),
                message: format!("字段名 '{}' 重复", field.name),
            });
        }

        if field.field_type == FieldType::Select && field.options.is_empty() {
            errors.push(ValidationError {
                path: path.clone(),
                message: "Select 字段必须提供 options".to_string(),
            });
        }

        if matches!(field.field_type, FieldType::Array | FieldType::Group)
            && field.sub_fields.is_empty()
        {
            errors.push(ValidationError {
                path: path.clone(),
                message: "Array/Group 字段必须提供 sub_fields".to_string(),
            });
        }

        if !field.sub_fields.is_empty() {
            validate_fields(&path, &field.sub_fields, errors);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BlockDefinition, Collection, Global};

    fn valid_config() -> Config {
        Config::new()
            .collection(
                Collection::new("posts")
                    .field(Field::new("title", FieldType::Text).required())
                    .field(Field::new("status", FieldType::Select).options(vec!["draft".into(), "published".into()])),
            )
            .global(Global::new("site_settings").field(Field::new("site_title", FieldType::Text)))
    }

    #[test]
    fn valid_config_has_no_errors() {
        assert!(validate(&valid_config()).is_empty());
    }

    #[test]
    fn blocks_field_with_known_definition_is_valid() {
        let config = Config::new()
            .block(BlockDefinition::new("hero").field(Field::new("title", FieldType::Text)))
            .collection(
                Collection::new("pages").field(
                    Field::new("layout", FieldType::Blocks).blocks(vec!["hero".to_string()]),
                ),
            );
        assert!(validate(&config).is_empty());
    }

    #[test]
    fn blocks_field_with_unknown_definition_is_rejected() {
        let config = Config::new().collection(
            Collection::new("pages").field(
                Field::new("layout", FieldType::Blocks).blocks(vec!["missing".to_string()]),
            ),
        );
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("allowed_blocks 指向不存在的区块")));
    }

    #[test]
    fn duplicate_block_slug_is_rejected() {
        let config = Config::new()
            .block(BlockDefinition::new("hero"))
            .block(BlockDefinition::new("hero"));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("block slug 'hero' 重复")));
    }

    #[test]
    fn duplicate_collection_slug_is_rejected() {
        let config = Config::new()
            .collection(Collection::new("posts"))
            .collection(Collection::new("posts"));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("重复")));
    }

    #[test]
    fn invalid_slug_is_rejected() {
        let config = Config::new().collection(Collection::new("Invalid Slug"));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("slug 只能包含")));
    }

    #[test]
    fn duplicate_field_name_is_rejected() {
        let config = Config::new().collection(
            Collection::new("posts")
                .field(Field::new("title", FieldType::Text))
                .field(Field::new("title", FieldType::Number)),
        );
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("字段名 'title' 重复")));
    }

    #[test]
    fn select_without_options_is_rejected() {
        let config = Config::new()
            .collection(Collection::new("posts").field(Field::new("status", FieldType::Select)));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("Select 字段必须提供 options")));
    }

    #[test]
    fn relationship_to_missing_collection_is_rejected() {
        let config = Config::new().collection(
            Collection::new("posts")
                .field(Field::new("author", FieldType::Relationship).relation("users")),
        );
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("不存在的 collection 'users'")));
    }

    #[test]
    fn relationship_without_relation_is_rejected() {
        let config = Config::new()
            .collection(Collection::new("posts").field(Field::new("author", FieldType::Relationship)));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("必须指定 relation")));
    }

    #[test]
    fn global_slug_conflicting_with_collection_is_rejected() {
        let config = Config::new()
            .collection(Collection::new("posts"))
            .global(Global::new("posts"));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("与 collection 冲突")));
    }

    #[test]
    fn use_as_title_missing_field_is_rejected() {
        let config = Config::new()
            .collection(Collection::new("posts").field(Field::new("title", FieldType::Text)).use_as_title("missing"));
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("use_as_title 'missing' 指向不存在的字段")));
    }

    #[test]
    fn empty_relation_is_rejected() {
        let config = Config::new().collection(
            Collection::new("posts")
                .field(Field::new("author", FieldType::Relationship).relation("")),
        );
        let errors = validate(&config);
        assert!(errors.iter().any(|e| e.message.contains("relation 不能为空字符串")));
    }
}
