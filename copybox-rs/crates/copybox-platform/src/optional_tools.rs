#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionalToolInfo {
    pub id: &'static str,
    pub title_zh: &'static str,
    pub title_en: &'static str,
    pub purpose_zh: &'static str,
    pub purpose_en: &'static str,
    pub installed: bool,
    pub partial_note_zh: String,
    pub partial_note_en: String,
    pub detected_bin: String,
    pub install_cmd_debian: &'static str,
    pub install_cmd_arch: &'static str,
    pub install_cmd_fedora: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinuxEnvDiagnostics {
    pub distro_family: String,
    pub distro_name: String,
    pub display_label: String,
    pub tools: Vec<OptionalToolInfo>,
}

impl LinuxEnvDiagnostics {
    pub fn recommended_install_cmd<'a>(&self, tool: &'a OptionalToolInfo) -> &'a str {
        match self.distro_family.as_str() {
            "arch" => tool.install_cmd_arch,
            "fedora" => tool.install_cmd_fedora,
            _ => tool.install_cmd_debian,
        }
    }

    pub fn find_tool(&self, id: &str) -> Option<&OptionalToolInfo> {
        self.tools.iter().find(|t| t.id == id)
    }
}
