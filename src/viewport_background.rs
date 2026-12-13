pub(crate) fn parse(expected: Option<&str>, message: &str) -> Option<iced::Color> {
    #[derive(serde::Deserialize)]
    struct Background {
        url: String,
        color: [u8; 4],
    }
    if message.len() > 4096 {
        return None;
    }
    let data: Background = serde_json::from_str(message).ok()?;
    if expected != Some(data.url.as_str()) || data.color[3] != 255 {
        return None;
    }
    Some(iced::Color::from_rgb8(
        data.color[0],
        data.color[1],
        data.color[2],
    ))
}
