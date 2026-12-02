fn main() {
    // 注入自定义清单：必须声明 Win10 的 supportedOS，否则 shell 会把
    // CLSID_TaskbarList 降级到 ITaskbarList 一代，ITaskbarList3 直接 E_NOINTERFACE。
    // 详见 app.manifest 顶部注释。
    tauri_build::try_build(
        tauri_build::Attributes::new().windows_attributes(
            tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest")),
        ),
    )
    .expect("tauri-build 失败");
}
