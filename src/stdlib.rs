pub fn get(path: &str) -> Option<&'static str> {
    match path {
        "test" => Some(include_str!("../std/test.leyo")),
        _ => None,
    }
}
