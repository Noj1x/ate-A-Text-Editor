use arboard::Clipboard;
use std::fs;
use std::path::PathBuf;

// Dùng 4 dấu cách cho Tab để tránh lệch cột hiển thị giữa các terminal
pub const TAB: &str = "    ";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub row: usize,
    pub col: usize, // Chỉ số theo ký tự (char), không phải byte, để an toàn với UTF-8
}

pub fn line_char_len(s: &str) -> usize {
    s.chars().count()
}

pub fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

pub fn slice_chars(s: &str, start_char: usize, end_char: usize) -> &str {
    if start_char >= end_char {
        return "";
    }
    let start_b = char_to_byte_idx(s, start_char);
    let end_b = char_to_byte_idx(s, end_char);
    &s[start_b..end_b]
}

fn matching_close(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        _ => None,
    }
}

pub struct Editor {
    pub lines: Vec<String>,
    pub cursor: Pos,
    pub selection_anchor: Option<Pos>,
    pub scroll_row: usize,
    pub scroll_col: usize,
    pub last_view_height: usize,
    pub status_msg: String,
    pub file_path: Option<PathBuf>,
    pub dirty: bool,
    pub text_area: (u16, u16, u16, u16),
    pub follow_cursor: bool,
    clipboard: Option<Clipboard>,
    internal_clipboard: String, // Dự phòng nếu chạy trên terminal không có GUI clipboard
}

impl Editor {
    pub fn new() -> Self {
        Self {
            lines: vec![
                "#include <iostream>".to_string(),
                "".to_string(),
                "int main() {".to_string(),
                "    std::cout << \"Hello, C++ TUI!\" << std::endl;".to_string(),
                "    ".to_string(),
                "    return 0;".to_string(),
                "}".to_string(),
            ],
            cursor: Pos { row: 4, col: 4 },
            selection_anchor: None,
            scroll_row: 0,
            scroll_col: 0,
            last_view_height: 20,
            status_msg: "ate: A Text Editor, bấm Enter sau '{', hoặc Ctrl+A/C/V/S".to_string(),
            file_path: None,
            dirty: false,
            clipboard: Clipboard::new().ok(),
            internal_clipboard: String::new(),
            text_area: (0, 0, 0, 0),
            follow_cursor: true,
        }
    }

    pub fn from_file(path: PathBuf) -> Self {
        let mut editor = Self::new();
        editor.cursor = Pos { row: 0, col: 0 };

        if path.exists() {
            match fs::read_to_string(&path) {
                Ok(content) => {
                    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
                    let lines: Vec<String> = normalized
                        .split('\n')
                        .map(|s| s.replace('\t', TAB))
                        .collect();
                    editor.lines = if lines.is_empty() {
                        vec![String::new()]
                    } else {
                        lines
                    };
                    editor.status_msg = format!("Đã mở: {}", path.display());
                }
                Err(err) => {
                    editor.lines = vec![String::new()];
                    editor.status_msg = format!("Lỗi mở file: {}", err);
                }
            }
        } else {
            editor.lines = vec![String::new()];
            editor.status_msg = format!("File mới: {} (Ctrl+S để lưu)", path.display());
        }

        editor.file_path = Some(path);
        editor.dirty = false;
        editor
    }

    pub fn save(&mut self) {
        let path = match &self.file_path {
            Some(p) => p.clone(),
            None => {
                self.status_msg =
                    "Chưa có tên file! Hãy mở bằng: cargo run -- ten_file.cpp".to_string();
                return;
            }
        };

        let content = self.lines.join("\n");
        match fs::write(&path, content) {
            Ok(_) => {
                self.dirty = false;
                self.status_msg = format!("Đã lưu: {}", path.display());
            }
            Err(err) => {
                self.status_msg = format!("Lỗi khi lưu: {}", err);
            }
        }
    }

    fn clamp_col(&mut self) {
        let max_col = line_char_len(&self.lines[self.cursor.row]);
        if self.cursor.col > max_col {
            self.cursor.col = max_col;
        }
    }

    pub fn selection_range(&self) -> Option<(Pos, Pos)> {
        let anchor = self.selection_anchor?;
        if anchor == self.cursor {
            None
        } else if anchor < self.cursor {
            Some((anchor, self.cursor))
        } else {
            Some((self.cursor, anchor))
        }
    }

    fn update_selection_anchor(&mut self, extend: bool) {
        if extend {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some(self.cursor);
            }
        } else {
            self.selection_anchor = None;
        }
    }

    pub fn select_all(&mut self) {
        self.selection_anchor = Some(Pos { row: 0, col: 0 });
        let last_row = self.lines.len().saturating_sub(1);
        let last_col = line_char_len(&self.lines[last_row]);
        self.cursor = Pos {
            row: last_row,
            col: last_col,
        };
        self.status_msg = "Đã chọn toàn bộ".to_string();
    }

    fn get_selected_text(&self) -> Option<String> {
        let (start, end) = self.selection_range()?;
        if start.row == end.row {
            Some(slice_chars(&self.lines[start.row], start.col, end.col).to_string())
        } else {
            let mut out = String::new();
            let start_b = char_to_byte_idx(&self.lines[start.row], start.col);
            out.push_str(&self.lines[start.row][start_b..]);
            for r in (start.row + 1)..end.row {
                out.push('\n');
                out.push_str(&self.lines[r]);
            }
            let end_b = char_to_byte_idx(&self.lines[end.row], end.col);
            out.push('\n');
            out.push_str(&self.lines[end.row][..end_b]);
            Some(out)
        }
    }

    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selection_range() else {
            return false;
        };
        if start.row == end.row {
            let start_b = char_to_byte_idx(&self.lines[start.row], start.col);
            let end_b = char_to_byte_idx(&self.lines[start.row], end.col);
            self.lines[start.row].drain(start_b..end_b);
        } else {
            let start_b = char_to_byte_idx(&self.lines[start.row], start.col);
            let end_b = char_to_byte_idx(&self.lines[end.row], end.col);
            let suffix = self.lines[end.row][end_b..].to_string();
            self.lines[start.row].truncate(start_b);
            self.lines[start.row].push_str(&suffix);
            self.lines.drain((start.row + 1)..=end.row);
        }
        self.cursor = start;
        self.selection_anchor = None;
        true
    }

    pub fn copy_selection(&mut self) {
        if let Some(text) = self.get_selected_text() {
            self.internal_clipboard = text.clone();
            if let Some(cb) = self.clipboard.as_mut() {
                if cb.set_text(text).is_ok() {
                    self.status_msg = "Đã copy vào clipboard hệ thống".to_string();
                    return;
                }
            }
            self.status_msg = "Đã copy (bộ nhớ tạm nội bộ)".to_string();
        } else {
            self.status_msg = "Chưa chọn vùng văn bản nào".to_string();
        }
    }

    pub fn paste_clipboard(&mut self) {
        let text = self
            .clipboard
            .as_mut()
            .and_then(|cb| cb.get_text().ok())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.internal_clipboard.clone());

        if !text.is_empty() {
            self.insert_text(&text);
            self.status_msg = "Đã paste".to_string();
        } else {
            self.status_msg = "Clipboard đang trống".to_string();
        }
    }

    pub fn insert_text(&mut self, raw: &str) {
        self.delete_selection();
        let normalized = raw
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\t', TAB);
        let parts: Vec<&str> = normalized.split('\n').collect();
        let byte_idx = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col);

        if parts.len() == 1 {
            self.lines[self.cursor.row].insert_str(byte_idx, parts[0]);
            self.cursor.col += line_char_len(parts[0]);
        } else {
            let tail = self.lines[self.cursor.row][byte_idx..].to_string();
            self.lines[self.cursor.row].truncate(byte_idx);
            self.lines[self.cursor.row].push_str(parts[0]);

            let insert_at = self.cursor.row + 1;
            for (i, part) in parts[1..].iter().enumerate() {
                let mut new_line = (*part).to_string();
                if i == parts.len() - 2 {
                    new_line.push_str(&tail);
                }
                self.lines.insert(insert_at + i, new_line);
            }

            self.cursor.row += parts.len() - 1;
            self.cursor.col = line_char_len(parts.last().unwrap());
        }
        self.dirty = true;
        self.status_msg.clear();
    }

    pub fn insert_char(&mut self, ch: char) {
        self.delete_selection();
        let next_char = self.lines[self.cursor.row].chars().nth(self.cursor.col);

        if matches!(ch, ')' | ']' | '}' | '"' | '\'') && next_char == Some(ch) {
            self.cursor.col += 1;
            self.status_msg.clear();
            return;
        }

        let byte_idx = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col);
        if let Some(close) = matching_close(ch) {
            let pair = format!("{}{}", ch, close);
            self.lines[self.cursor.row].insert_str(byte_idx, &pair);
            self.cursor.col += 1;
        } else {
            self.lines[self.cursor.row].insert(byte_idx, ch);
            self.cursor.col += 1;
        }
        self.dirty = true;
        self.status_msg.clear();
    }

    pub fn insert_newline(&mut self) {
        self.delete_selection();
        let byte_idx = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col);
        let before = self.lines[self.cursor.row][..byte_idx].to_string();
        let after = self.lines[self.cursor.row][byte_idx..].to_string();

        let base_indent: String = before.chars().take_while(|c| c.is_whitespace()).collect();
        let open_brace = before.trim_end().ends_with('{');
        let close_brace = after.trim_start().starts_with('}');

        if open_brace && close_brace {
            let inner_indent = format!("{}{}", base_indent, TAB);
            let new_col = line_char_len(&inner_indent);
            self.lines[self.cursor.row] = before;
            self.lines.insert(self.cursor.row + 1, inner_indent);
            self.lines.insert(
                self.cursor.row + 2,
                format!("{}{}", base_indent, after.trim_start()),
            );
            self.cursor.row += 1;
            self.cursor.col = new_col;
        } else {
            let indent = if open_brace {
                format!("{}{}", base_indent, TAB)
            } else {
                base_indent
            };
            let new_col = line_char_len(&indent);
            self.lines[self.cursor.row] = before;
            self.lines
                .insert(self.cursor.row + 1, format!("{}{}", indent, after));
            self.cursor.row += 1;
            self.cursor.col = new_col;
        }
        self.dirty = true;
        self.status_msg.clear();
    }

    pub fn backspace(&mut self) {
        if self.delete_selection() {
            self.dirty = true;
            self.status_msg.clear();
            return;
        }
        if self.cursor.col > 0 {
            let prev_char = self.lines[self.cursor.row].chars().nth(self.cursor.col - 1);
            let next_char = self.lines[self.cursor.row].chars().nth(self.cursor.col);

            let delete_pair = match (prev_char, next_char) {
                (Some(open), Some(close)) => matching_close(open) == Some(close),
                _ => false,
            };

            let start_b = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col - 1);
            let end_col = if delete_pair {
                self.cursor.col + 1
            } else {
                self.cursor.col
            };
            let end_b = char_to_byte_idx(&self.lines[self.cursor.row], end_col);
            self.lines[self.cursor.row].drain(start_b..end_b);
            self.cursor.col -= 1;
            self.dirty = true;
        } else if self.cursor.row > 0 {
            let current_line = self.lines.remove(self.cursor.row);
            self.cursor.row -= 1;
            self.cursor.col = line_char_len(&self.lines[self.cursor.row]);
            self.lines[self.cursor.row].push_str(&current_line);
            self.dirty = true;
        }
        self.status_msg.clear();
    }

    pub fn delete_char(&mut self) {
        if self.delete_selection() {
            self.dirty = true;
            self.status_msg.clear();
            return;
        }
        let line_len = line_char_len(&self.lines[self.cursor.row]);
        if self.cursor.col < line_len {
            let start_b = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col);
            let end_b = char_to_byte_idx(&self.lines[self.cursor.row], self.cursor.col + 1);
            self.lines[self.cursor.row].drain(start_b..end_b);
            self.dirty = true;
        } else if self.cursor.row + 1 < self.lines.len() {
            let next_line = self.lines.remove(self.cursor.row + 1);
            self.lines[self.cursor.row].push_str(&next_line);
            self.dirty = true;
        }
        self.status_msg.clear();
    }

    pub fn move_left(&mut self, extend: bool) {
        self.update_selection_anchor(extend);
        if self.cursor.col > 0 {
            self.cursor.col -= 1;
        } else if self.cursor.row > 0 {
            self.cursor.row -= 1;
            self.cursor.col = line_char_len(&self.lines[self.cursor.row]);
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        self.update_selection_anchor(extend);
        let line_len = line_char_len(&self.lines[self.cursor.row]);
        if self.cursor.col < line_len {
            self.cursor.col += 1;
        } else if self.cursor.row + 1 < self.lines.len() {
            self.cursor.row += 1;
            self.cursor.col = 0;
        }
    }

    pub fn move_up(&mut self, extend: bool) {
        self.update_selection_anchor(extend);
        if self.cursor.row > 0 {
            self.cursor.row -= 1;
            self.clamp_col();
        }
    }

    pub fn move_down(&mut self, extend: bool) {
        self.update_selection_anchor(extend);
        if self.cursor.row + 1 < self.lines.len() {
            self.cursor.row += 1;
            self.clamp_col();
        }
    }

    pub fn move_home(&mut self, extend: bool) {
        self.update_selection_anchor(extend);
        self.cursor.col = 0;
    }

    pub fn move_end(&mut self, extend: bool) {
        self.update_selection_anchor(extend);
        self.cursor.col = line_char_len(&self.lines[self.cursor.row]);
    }

    pub fn move_page(&mut self, dir: isize, extend: bool) {
        self.update_selection_anchor(extend);
        let step = self.last_view_height.max(1);
        if dir < 0 {
            self.cursor.row = self.cursor.row.saturating_sub(step);
        } else {
            let max_row = self.lines.len().saturating_sub(1);
            self.cursor.row = (self.cursor.row + step).min(max_row);
        }
        self.clamp_col();
    }

    pub fn ensure_visible(&mut self, view_height: usize, view_width: usize) {
        if view_height == 0 || view_width == 0 {
            return;
        }
        if self.cursor.row < self.scroll_row {
            self.scroll_row = self.cursor.row;
        } else if self.cursor.row >= self.scroll_row + view_height {
            self.scroll_row = self.cursor.row + 1 - view_height;
        }

        if self.cursor.col < self.scroll_col {
            self.scroll_col = self.cursor.col;
        } else if self.cursor.col >= self.scroll_col + view_width {
            self.scroll_col = self.cursor.col + 1 - view_width;
        }
    }
    pub fn toggle_comment(&mut self) {
        let line = &mut self.lines[self.cursor.row];
        if line.starts_with("//"){
            line.drain(..2);
            self.cursor.col = self.cursor.col.saturating_sub(2);
        }
        else{
            line.insert_str(0, "//");
            self.cursor.col += 2;
        }
        self.dirty = true;
    }
    pub fn set_cursor_from_screen(&mut self, mouse_col: u16, mouse_row: u16, extend: bool) {
        let (x, y, width, height) = self.text_area;
        // Bỏ qua nếu bấm ra ngoài vùng soạn thảo
        if width == 0 || height == 0 {
            return;
        }
        if mouse_col < x || mouse_col >= x + width || mouse_row < y || mouse_row >= y + height {
            return;
        }

        // Quy đổi từ tọa độ màn hình sang row/col trong file (có cộng độ cuộn scroll)
        let target_row = self.scroll_row + (mouse_row - y) as usize;
        let clamped_row = target_row.min(self.lines.len().saturating_sub(1));

        let target_col = self.scroll_col + (mouse_col - x) as usize;
        let max_col = line_char_len(&self.lines[clamped_row]);
        let clamped_col = target_col.min(max_col);

        self.update_selection_anchor(extend);
        self.cursor = Pos {
            row: clamped_row,
            col: clamped_col,
        };
    }
}