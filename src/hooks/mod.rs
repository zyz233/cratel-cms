use std::sync::Arc;

use serde_json::Value;

/// Hook 回调：可修改文档数据；返回 Err 表示失败。
pub type HookFn = Arc<dyn Fn(&mut Value, &HookContext) -> Result<(), String> + Send + Sync>;

#[derive(Debug, Clone)]
pub struct HookContext {
    pub collection: String,
    pub operation: &'static str,
    pub actor: Option<String>,
    pub doc_id: Option<String>,
}

#[derive(Clone)]
pub struct NamedHook {
    pub name: String,
    pub hook: HookFn,
}

impl NamedHook {
    pub fn new(name: impl Into<String>, hook: HookFn) -> Self {
        Self {
            name: name.into(),
            hook,
        }
    }
}

/// 便捷构造：把闭包包装成带名字的 hook。
pub fn hook<F>(name: impl Into<String>, function: F) -> NamedHook
where
    F: Fn(&mut Value, &HookContext) -> Result<(), String> + Send + Sync + 'static,
{
    NamedHook::new(name, Arc::new(function))
}

#[derive(Default, Clone)]
pub struct HookConfig {
    pub before_validate: Vec<NamedHook>,
    pub before_change: Vec<NamedHook>,
    pub after_change: Vec<NamedHook>,
    pub before_delete: Vec<NamedHook>,
    pub after_delete: Vec<NamedHook>,
    pub before_read: Vec<NamedHook>,
    pub after_read: Vec<NamedHook>,
}

impl HookConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn before_validate(mut self, value: NamedHook) -> Self {
        self.before_validate.push(value);
        self
    }

    pub fn before_change(mut self, value: NamedHook) -> Self {
        self.before_change.push(value);
        self
    }

    pub fn after_change(mut self, value: NamedHook) -> Self {
        self.after_change.push(value);
        self
    }

    pub fn before_delete(mut self, value: NamedHook) -> Self {
        self.before_delete.push(value);
        self
    }

    pub fn after_delete(mut self, value: NamedHook) -> Self {
        self.after_delete.push(value);
        self
    }

    pub fn before_read(mut self, value: NamedHook) -> Self {
        self.before_read.push(value);
        self
    }

    pub fn after_read(mut self, value: NamedHook) -> Self {
        self.after_read.push(value);
        self
    }
}

impl std::fmt::Debug for HookConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn names(hooks: &[NamedHook]) -> Vec<String> {
            hooks.iter().map(|item| item.name.clone()).collect()
        }
        formatter
            .debug_struct("HookConfig")
            .field("before_validate", &names(&self.before_validate))
            .field("before_change", &names(&self.before_change))
            .field("after_change", &names(&self.after_change))
            .field("before_delete", &names(&self.before_delete))
            .field("after_delete", &names(&self.after_delete))
            .field("before_read", &names(&self.before_read))
            .field("after_read", &names(&self.after_read))
            .finish()
    }
}

impl PartialEq for HookConfig {
    fn eq(&self, other: &Self) -> bool {
        fn same(a: &[NamedHook], b: &[NamedHook]) -> bool {
            a.len() == b.len() && a.iter().zip(b).all(|(left, right)| left.name == right.name)
        }
        same(&self.before_validate, &other.before_validate)
            && same(&self.before_change, &other.before_change)
            && same(&self.after_change, &other.after_change)
            && same(&self.before_delete, &other.before_delete)
            && same(&self.after_delete, &other.after_delete)
            && same(&self.before_read, &other.before_read)
            && same(&self.after_read, &other.after_read)
    }
}

/// 执行 before 类 hook；任一失败即中止，数据保持未写库。
pub fn run_before(
    hooks: &[NamedHook],
    context: &HookContext,
    data: &mut Value,
) -> Result<(), String> {
    for named in hooks {
        (named.hook)(data, context).map_err(|error| format!("hook '{}' 失败：{}", named.name, error))?;
    }
    Ok(())
}

/// 执行 after 类 hook；失败只记录日志，不影响主操作结果。
pub fn run_after(hooks: &[NamedHook], context: &HookContext, data: &mut Value) {
    for named in hooks {
        if let Err(error) = (named.hook)(data, context) {
            eprintln!(
                "[hook] {} 在 {}/{} 失败：{}",
                named.name,
                context.operation,
                context.collection,
                error
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context() -> HookContext {
        HookContext {
            collection: "posts".to_string(),
            operation: "create",
            actor: None,
            doc_id: None,
        }
    }

    #[test]
    fn before_hooks_run_in_order_and_mutate_data() {
        let config = HookConfig::new()
            .before_validate(hook("first", |data, _| {
                data["order"] = json!("first");
                Ok(())
            }))
            .before_validate(hook("second", |data, _| {
                data["order"] = json!(format!("{},second", data["order"].as_str().unwrap_or("")));
                Ok(())
            }));

        let mut data = json!({});
        run_before(&config.before_validate, &context(), &mut data).unwrap();
        assert_eq!(data["order"], "first,second");
    }

    #[test]
    fn before_hook_error_stops_chain() {
        let config = HookConfig::new()
            .before_change(hook("bad", |_, _| Err("boom".to_string())))
            .before_change(hook("never", |data, _| {
                data["reached"] = json!(true);
                Ok(())
            }));

        let mut data = json!({});
        let error = run_before(&config.before_change, &context(), &mut data).unwrap_err();
        assert!(error.contains("hook 'bad'"));
        assert!(data.get("reached").is_none());
    }

    #[test]
    fn after_hook_error_does_not_stop_remaining_hooks() {
        let config = HookConfig::new()
            .after_change(hook("bad", |_, _| Err("boom".to_string())))
            .after_change(hook("good", |data, _| {
                data["done"] = json!(true);
                Ok(())
            }));

        let mut data = json!({});
        run_after(&config.after_change, &context(), &mut data);
        assert_eq!(data["done"], true);
    }
}
