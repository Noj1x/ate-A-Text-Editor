use crate::editor::{line_char_len, slice_chars, Editor};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

pub fn render(frame: &mut Frame, editor: &mut Editor) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(2)])
        .split(frame.area());

    let block = Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            " ate: A Text Editor ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ));

    let inner = block.inner(chunks[0]);
    let view_height = inner.height as usize;
    let view_width = inner.width as usize;
    let num_digits = editor.lines.len().to_string().len().max(3);
    let gutter_width = (num_digits + 3) as u16; // VD: "  1 | "
    let text_width = inner.width.saturating_sub(gutter_width) as usize;
    editor.text_area = (
        inner.x + gutter_width,
        inner.y,
        text_width as u16,
        view_height as u16,
    );

    editor.last_view_height = view_height.max(1);
    if editor.follow_cursor {
        editor.ensure_visible(view_height, view_width);
        editor.follow_cursor = false; // Đã cuộn theo con trỏ xong thì tắt cờ
    }

    let selection = editor.selection_range();
    let vis_start = editor.scroll_col;
    let vis_end = editor.scroll_col + text_width;
    let end_row = (editor.scroll_row + view_height).min(editor.lines.len());

    let mut visible_lines = Vec::with_capacity(end_row.saturating_sub(editor.scroll_row));
    for row in editor.scroll_row..end_row {
        let mut spans = vec![Span::styled(
            format!("{:>width$} | ", row + 1, width = num_digits),
            Style::default().fg(Color::DarkGray),
        )];

        let line_text = &editor.lines[row];
        let line_len = line_char_len(line_text);

        if let Some((sel_start, sel_end)) = selection {
            if row >= sel_start.row && row <= sel_end.row {
                let s_col = if row == sel_start.row { sel_start.col } else { 0 };
                let e_col = if row == sel_end.row {
                    sel_end.col
                } else {
                    line_len
                };

                let sel_from = s_col.clamp(vis_start, vis_end);
                let sel_to = e_col.clamp(vis_start, vis_end);

                let before_str = slice_chars(line_text, vis_start, sel_from);
                let selected_str = slice_chars(line_text, sel_from, sel_to);
                let after_str = slice_chars(line_text, sel_to, vis_end);

                if !before_str.is_empty() {
                    spans.push(Span::raw(before_str.to_string()));
                }
                if !selected_str.is_empty() {
                    spans.push(Span::styled(
                        selected_str.to_string(),
                        Style::default().bg(Color::Blue).fg(Color::White),
                    ));
                } else if row < sel_end.row
                    && sel_from == sel_to
                    && line_len <= vis_end
                    && s_col <= vis_end
                {
                    spans.push(Span::styled(
                        " ",
                        Style::default().bg(Color::Blue).fg(Color::White),
                    ));
                }
                if !after_str.is_empty() {
                    spans.push(Span::raw(after_str.to_string()));
                }
            } else {
                spans.push(Span::raw(
                    slice_chars(line_text, vis_start, vis_end).to_string(),
                ));
            }
        } else {
            spans.push(Span::raw(
                slice_chars(line_text, vis_start, vis_end).to_string(),
            ));
        }

        visible_lines.push(Line::from(spans));
    }

    let editor_widget = Paragraph::new(visible_lines).block(block);
    frame.render_widget(editor_widget, chunks[0]);

    // Thanh trạng thái ở đáy
    let status_info = format!(
        " Ln {}, Col {} | Dòng: {} | {}",
        editor.cursor.row + 1,
        editor.cursor.col + 1,
        editor.lines.len(),
        editor.status_msg
    );
    let shortcuts = " Esc: Thoát | Ctrl+A: Chọn hết | Ctrl+C/V: Copy/Paste | Shift+Mũi tên: Bôi đen | Tab: 4 dấu cách";

    let status_bar = Paragraph::new(vec![
        Line::from(Span::styled(
            status_info,
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(shortcuts, Style::default().fg(Color::Gray))),
    ]);
    frame.render_widget(status_bar, chunks[1]);

    // Đặt vị trí con trỏ nhấp nháy của terminal
    if view_height > 0 && text_width > 0 {
        let cursor_x =
            inner.x + gutter_width + (editor.cursor.col.saturating_sub(editor.scroll_col)) as u16;
        let cursor_y = inner.y + (editor.cursor.row.saturating_sub(editor.scroll_row)) as u16;
        if cursor_x < inner.x + inner.width && cursor_y < inner.y + inner.height {
            frame.set_cursor_position((cursor_x, cursor_y));
        }
    }
}