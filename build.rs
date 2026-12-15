fn main() {
    println!("cargo:rerun-if-changed=wtf.ico");
    println!("cargo:rerun-if-changed=pause.ico");
    println!("cargo:rerun-if-changed=ui/app.ts");
    println!("cargo:rerun-if-changed=ui/tsconfig.json");
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "node_modules\\.bin\\tsc.cmd", "-p", "ui"])
        .status()
        .unwrap();
    assert!(status.success(), "Run pnpm install before compiling WTF");
    tauri_winres::WindowsResource::new()
        .set_icon("wtf.ico")
        .set_icon_with_id("pause.ico", "32513")
        .set("ProductName", "Where Time Flew")
        .set("FileDescription", "WTF — Where Time Flew")
        .compile()
        .unwrap();
}
