use serde::{Deserialize, Serialize};

/// 操作级 / 文档级访问规则。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessRule {
    #[default]
    Anyone,
    Authenticated,
    /// 仅文档创建者可操作；admin 角色始终放行。
    Owner,
    HasRole(Vec<String>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionAccess {
    #[serde(default)]
    pub create: AccessRule,
    #[serde(default)]
    pub read: AccessRule,
    #[serde(default)]
    pub update: AccessRule,
    #[serde(default)]
    pub delete: AccessRule,
}

impl CollectionAccess {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create(mut self, rule: AccessRule) -> Self {
        self.create = rule;
        self
    }

    pub fn read(mut self, rule: AccessRule) -> Self {
        self.read = rule;
        self
    }

    pub fn update(mut self, rule: AccessRule) -> Self {
        self.update = rule;
        self
    }

    pub fn delete(mut self, rule: AccessRule) -> Self {
        self.delete = rule;
        self
    }

    pub fn all(mut self, rule: AccessRule) -> Self {
        self.create = rule.clone();
        self.read = rule.clone();
        self.update = rule.clone();
        self.delete = rule;
        self
    }
}

/// 当前请求者，由 JWT 解析得到；未登录时为空。
#[derive(Debug, Clone, Default)]
pub struct Principal {
    pub user_id: Option<String>,
    pub roles: Vec<String>,
}

impl Principal {
    pub fn is_authenticated(&self) -> bool {
        self.user_id.is_some()
    }

    pub fn has_role(&self, role: &str) -> bool {
        self.roles.iter().any(|r| r == role)
    }

    pub fn is_allowed(&self, rule: &AccessRule, owner_id: Option<&str>) -> bool {
        if self.has_role("admin") {
            return true;
        }
        match rule {
            AccessRule::Anyone => true,
            AccessRule::Authenticated => self.is_authenticated(),
            AccessRule::Owner => owner_id.is_some_and(|owner| Some(owner) == self.user_id.as_deref()),
            AccessRule::HasRole(roles) => roles.iter().any(|role| self.has_role(role)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: &str, roles: &[&str]) -> Principal {
        Principal {
            user_id: Some(id.to_string()),
            roles: roles.iter().map(|r| r.to_string()).collect(),
        }
    }

    #[test]
    fn anonymous_only_passes_anyone() {
        let anon = Principal::default();
        assert!(anon.is_allowed(&AccessRule::Anyone, None));
        assert!(!anon.is_allowed(&AccessRule::Authenticated, None));
        assert!(!anon.is_allowed(&AccessRule::Owner, Some("u1")));
        assert!(!anon.is_allowed(&AccessRule::HasRole(vec!["editor".into()]), None));
    }

    #[test]
    fn owner_matches_only_creator() {
        let editor = user("u1", &["editor"]);
        assert!(editor.is_allowed(&AccessRule::Owner, Some("u1")));
        assert!(!editor.is_allowed(&AccessRule::Owner, Some("u2")));
        assert!(!editor.is_allowed(&AccessRule::Owner, None));
    }

    #[test]
    fn admin_bypasses_all_rules() {
        let admin = user("root", &["admin"]);
        assert!(admin.is_allowed(&AccessRule::Owner, Some("someone-else")));
        assert!(admin.is_allowed(&AccessRule::HasRole(vec!["nobody".into()]), None));
    }

    #[test]
    fn role_rule_checks_membership() {
        let editor = user("u1", &["editor"]);
        assert!(editor.is_allowed(&AccessRule::HasRole(vec!["editor".into()]), None));
        assert!(!editor.is_allowed(&AccessRule::HasRole(vec!["viewer".into()]), None));
    }
}
