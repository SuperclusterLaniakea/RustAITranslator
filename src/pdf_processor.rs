use crate::sanitize::{sanitize_text, safe_truncate};
use crate::translator::LMStudioTranslator;
use pdfium_render::prelude::*;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use docx_rs::*;

pub struct PDFProcessor {
    pub translator: LMStudioTranslator,
    pub tx: mpsc::Sender<String>,
    pub cancel_flag: Arc<AtomicBool>,
    pub pause_flag: Arc<AtomicBool>,
    pub is_running: Arc<AtomicBool>,
}

impl PDFProcessor {
    pub fn process(&self, pdf_path: &str, output_path: &str, temp_dir: &Path) -> bool {
        let log = |msg: &str| { let _ = self.tx.send(msg.to_string()); };
        let progress = |p: i32| { let _ = self.tx.send(format!("PROGRESS:{}", p)); };

        log("  📄 正在提取内容（含格式）...");
        let elements = match self.extract_text_and_images(pdf_path, temp_dir) {
            Ok(v) => v,
            Err(e) => {
                log(&format!("  ❌ 提取失败: {}", e));
                return false;
            }
        };

        if elements.is_empty() {
            log("  ⚠️ 未提取到任何内容或已取消");
            return false;
        }

        let total_text_lines = elements.iter().filter(|e| e.element_type == "text_line").count();
        if total_text_lines > 0 {
            log(&format!("  📊 共 {} 行文本待翻译", total_text_lines));
        }

        let mut doc = Docx::new();
        let mut current_page = -1i16;
        let mut line_index = 0;

        for elem in &elements {
            if !self.is_running.load(Ordering::Relaxed) {
                log("  ⚠️ 任务已停止");
                return false;
            }
            while self.pause_flag.load(Ordering::Relaxed) && !self.cancel_flag.load(Ordering::Relaxed) && self.is_running.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
                log(&format!("  ⚠️ 已取消当前文件: {}", Path::new(pdf_path).file_name().unwrap().to_string_lossy()));
                return false;
            }

            if elem.page as i16 != current_page {
                if current_page >= 0 {
                    let mut para = Paragraph::new();
                    para.property = ParagraphProperty::new().page_break_before(true);
                    doc = doc.add_paragraph(para.add_run(Run::new().add_text("")));
                }
                current_page = elem.page as i16;
            }

            if elem.element_type == "text_line" {
                line_index += 1;
                let original = &elem.content;
                if original.trim().is_empty() { continue; }

                if total_text_lines > 0 {
                    let percent = ((line_index as f64 / total_text_lines as f64) * 100.0) as i32;
                    progress(percent);
                }

                let preview = safe_truncate(original, 60);
                log(&format!("      [{}/{}] 📝 原文: {}", line_index, total_text_lines, preview));

                if !self.is_running.load(Ordering::Relaxed) {
                    log("  ⚠️ 任务已停止");
                    return false;
                }
                let translated = self.translator.translate_paragraph(original);
                let translated = sanitize_text(&translated);
                let t_preview = safe_truncate(&translated, 60);
                log(&format!("             🌐 译文: {}", t_preview));

                doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(translated)));
                std::thread::sleep(std::time::Duration::from_millis(300));
            } else if elem.element_type == "image" {
                log("      图片已提取（未嵌入文档，请查看临时目录）");
            }
        }

        if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
            log(&format!("  ⚠️ 已取消当前文件: {}", Path::new(pdf_path).file_name().unwrap().to_string_lossy()));
            return false;
        }

        let xml = doc.build();
        match fs::File::create(output_path) {
            Ok(mut f) => {
                if let Err(e) = xml.pack(&mut f) {
                    log(&format!("  ❌ 写入文件失败: {}", e));
                    false
                } else {
                    log(&format!("  ✅ 已保存: {}", output_path));
                    true
                }
            }
            Err(e) => {
                log(&format!("  ❌ 创建文件失败: {}", e));
                false
            }
        }
    }

    fn extract_text_and_images(&self, pdf_path: &str, temp_dir: &Path) -> Result<Vec<ExtractedElement>, String> {
        let mut elements = Vec::new();
        let img_dir = temp_dir.join("images");
        fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_default();
        let dll_path = exe_dir.join("pdfium.dll");

        let pdfium = Pdfium::new(
            Pdfium::bind_to_library(dll_path)
                .or_else(|_| Pdfium::bind_to_system_library())
                .map_err(|e| format!("Failed to load PDFium: {}", e))?,
        );

        let doc = pdfium.load_pdf_from_file(pdf_path, None)
            .map_err(|e| format!("Failed to open PDF: {}", e))?;

        for page_num in 0..doc.pages().len() {
            if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
                return Ok(elements);
            }
            let page = doc.pages().get(page_num).map_err(|e| format!("{}", e))?;
            for obj in page.objects().iter() {
                if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
                    return Ok(elements);
                }
                match obj {
                    PdfPageObject::Text(ref text_obj) => {
                        let text = text_obj.text();
                        let clean = sanitize_text(&text);
                        if !clean.trim().is_empty() {
                            elements.push(ExtractedElement {
                                element_type: "text_line".to_string(),
                                content: clean,
                                page: page_num as u16,
                            });
                        }
                    }
                    PdfPageObject::Image(ref image_obj) => {
                        if let Ok(data) = image_obj.get_raw_image_data() {
                            let img_path = img_dir.join(format!("page_{}_img.png", page_num + 1));
                            if fs::write(&img_path, data).is_ok() {
                                elements.push(ExtractedElement {
                                    element_type: "image".to_string(),
                                    content: String::new(),
                                    page: page_num as u16,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(elements)
    }
}

struct ExtractedElement {
    element_type: String,
    content: String,
    page: u16,
}
