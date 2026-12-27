//! Символьная графика из яркости пикселей. Декодирование изображения выполняет интерфейс.
const RAMP: &[u8] = b"@%#*+=-:. ";

pub fn convert(gray: &[u8], width: usize, height: usize, columns: usize) -> Result<String, String> {
    if width == 0 || height == 0 || width.checked_mul(height) != Some(gray.len()) {
        return Err("Неверный размер изображения".into());
    }
    let columns = columns.clamp(1, 300).min(width);
    // Символ примерно вдвое выше своей ширины.
    let rows = (height * columns / width / 2).clamp(1, height);
    let mut out = String::with_capacity((columns + 1) * rows);
    for r in 0..rows {
        for c in 0..columns {
            let (x0, x1) = (c * width / columns, (c + 1) * width / columns);
            let (y0, y1) = (r * height / rows, (r + 1) * height / rows);
            let mut sum = 0usize;
            for y in y0..y1 {
                sum += gray[y * width + x0..y * width + x1]
                    .iter()
                    .map(|&v| usize::from(v))
                    .sum::<usize>();
            }
            let mean = sum / ((x1 - x0) * (y1 - y0));
            out.push(RAMP[mean * (RAMP.len() - 1) / 255] as char);
        }
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::convert;

    #[test]
    fn maps_brightness() {
        assert_eq!(convert(&[0, 255, 0, 255], 2, 2, 2).unwrap(), "@ \n");
        assert!(convert(&[0; 3], 2, 2, 2).is_err());
    }
}
