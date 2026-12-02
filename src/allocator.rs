pub(crate) fn configure_startup() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        use std::os::unix::process::CommandExt;
        #[cfg(feature = "benchmark")]
        if std::env::var_os("ENZIM_BENCH_SYSTEM_ALLOCATOR").is_some_and(|value| value == "1") {
            return;
        }
        let glibc = include_str!("../resources/startup-glibc.env");
        #[cfg(feature = "wpe")]
        let wpe = include_str!("../resources/startup-wpe.env");
        #[cfg(not(feature = "wpe"))]
        let wpe = "";
        let missing: Vec<_> = glibc
            .lines()
            .chain(wpe.lines())
            .filter_map(|line| line.split_once('='))
            .filter(|(key, _)| std::env::var_os(key).is_none())
            .collect();
        if missing.is_empty() {
            return;
        }
        let executable = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                eprintln!("Allocator startup defaults unavailable: {error}");
                return;
            }
        };
        // Re-exec seeds glibc before arena creation without mutating a threaded process's environment.
        let error = std::process::Command::new(executable)
            .args(std::env::args_os().skip(1))
            .envs(missing)
            .exec();
        eprintln!("Allocator startup defaults unavailable: {error}");
    }
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests;
