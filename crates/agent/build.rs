fn main() {
    // 固化配置只在 embedded-gl 特性下注入；环境变量变化要触发重新构建
    println!("cargo:rerun-if-env-changed=FURNACE_GL_SERVER_URL");
    println!("cargo:rerun-if-env-changed=FURNACE_GL_TOKEN");

    if std::env::var_os("CARGO_FEATURE_EMBEDDED_GL").is_none() {
        return;
    }
    let server_url = std::env::var("FURNACE_GL_SERVER_URL")
        .expect("embedded-gl 构建需要设置 FURNACE_GL_SERVER_URL");
    let token =
        std::env::var("FURNACE_GL_TOKEN").expect("embedded-gl 构建需要设置 FURNACE_GL_TOKEN");
    println!("cargo:rustc-env=FURNACE_GL_SERVER_URL={server_url}");
    println!("cargo:rustc-env=FURNACE_GL_TOKEN={token}");
}
