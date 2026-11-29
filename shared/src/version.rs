use git_version::git_version;

const AUTO_VERSION: &str = git_version!(
    prefix = concat!(env!("CARGO_PKG_VERSION"), " ("),
    suffix = ")",
    fallback = "unknown"
);

pub const VERSION: &str = match option_env!("GIT_VERSION") {
    Some(v) => v,
    None => AUTO_VERSION,
};
