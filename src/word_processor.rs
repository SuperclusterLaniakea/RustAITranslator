use crate::sanitize::{sanitize_text, safe_truncate};
use crate::translator::LMStudioTranslator;
use docx_rs::*;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

pub struct WordProcessor {
    pub translator: LMStudioTranslator,
    pub tx: mpsc::Sender<String>,
    pub cancel_flag: Arc<AtomicBool>,
    pub pause_flag: Arc<AtomicBool>,
    pub is_running: Arc<AtomicBool>,
}

impl WordProcessor {
    pub fn process(&self, docx_path: &str, output_path: &str, _temp_dir: &Path) -> bool {
        if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
            let _ = self.tx.send(format!("  ⚠️ 已取消当前文件: {}", Path::new(docx_path).file_name().unwrap().to_string_lossy()));
            return false;
        }

        let _ = self.tx.send("  📄 正在处理 Word 文档（保留格式）...".to_string());

        let input_bytes = match fs::read(docx_path) {
            Ok(b) => b,
            Err(e) => {
                let _ = self.tx.send(format!("  ❌ 读取文件失败: {}", e));
                return false;
            }
        };

        let src_docx = match read_docx(&input_bytes) {
            Ok(d) => d,
            Err(e) => {
                let _ = self.tx.send(format!("  ❌ 解析 Word 失败: {}", e));
                return false;
            }
        };

        let mut new_doc = Docx::new();
        let mut translated_count = 0;
        let mut total_paras = 0;

        for child in &src_docx.document.children {
            if let DocumentChild::Paragraph(para) = child {
                let has_text = para.children.iter().any(|c| {
                    if let ParagraphChild::Run(run) = c {
                        run.children.iter().any(|rc| matches!(rc, RunChild::Text(_)))
                    } else {
                        false
                    }
                });
                if has_text {
                    total_paras += 1;
                }
            }
        }
        if total_paras > 0 {
            let _ = self.tx.send(format!("  📊 共 {} 个段落待翻译", total_paras));
        }

        for child in &src_docx.document.children {
            if !self.is_running.load(Ordering::Relaxed) {
                let _ = self.tx.send("  ⚠️ 任务已停止".to_string());
                return false;
            }
            while self.pause_flag.load(Ordering::Relaxed) && !self.cancel_flag.load(Ordering::Relaxed) && self.is_running.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
                let _ = self.tx.send(format!("  ⚠️ 已取消当前文件: {}", Path::new(docx_path).file_name().unwrap().to_string_lossy()));
                return false;
            }

            match child {
                DocumentChild::Paragraph(para) => {
                    let mut para_text = String::new();
                    let mut has_any_run = false;
                    for pchild in &para.children {
                        if let ParagraphChild::Run(run) = pchild {
                            has_any_run = true;
                            for rchild in &run.children {
                                if let RunChild::Text(t) = rchild {
                                    para_text.push_str(&t.text);
                                }
                            }
                        }
                    }
                    let para_text = para_text.trim().to_string();
                    if !para_text.is_empty() && has_any_run {
                        translated_count += 1;
                        if total_paras > 0 {
                            let percent = ((translated_count as f64 / total_paras as f64) * 100.0) as i32;
                            let _ = self.tx.send(format!("PROGRESS:{}", percent));
                        }

                        let preview = safe_truncate(&para_text, 60);
                        let _ = self.tx.send(format!("      [{}/{}] 📝 原文: {}", translated_count, total_paras, preview));

                        if !self.is_running.load(Ordering::Relaxed) {
                            let _ = self.tx.send("  ⚠️ 任务已停止".to_string());
                            return false;
                        }
                        let translated = self.translator.translate_paragraph(&para_text);
                        let translated = sanitize_text(&translated);
                        let t_preview = safe_truncate(&translated, 60);
                        let _ = self.tx.send(format!("             🌐 译文: {}", t_preview));

                        let first_run_prop = para.children.iter().find_map(|c| {
                            if let ParagraphChild::Run(r) = c { Some(r.run_property.clone()) } else { None }
                        }).unwrap_or_default();

                        let mut new_para = Paragraph::new();
                        new_para.property = para.property.clone();
                        let mut new_run = Run::new();
                        new_run.run_property = first_run_prop;
                        new_run = new_run.add_text(translated);
                        new_para = new_para.add_run(new_run);
                        new_doc = new_doc.add_paragraph(new_para);
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    } else {
                        let mut new_para = Paragraph::new();
                        new_para.property = para.property.clone();
                        for pchild in &para.children {
                            if let ParagraphChild::Run(run) = pchild {
                                let mut new_run = Run::new();
                                new_run.run_property = run.run_property.clone();
                                for rchild in &run.children {
                                    if let RunChild::Text(t) = rchild {
                                        new_run = new_run.add_text(sanitize_text(&t.text));
                                    }
                                }
                                new_para = new_para.add_run(new_run);
                            }
                        }
                        new_doc = new_doc.add_paragraph(new_para);
                    }
                }
                DocumentChild::Table(table) => {
                    new_doc = new_doc.add_table((**table).clone());
                    new_doc = new_doc.add_paragraph(Paragraph::new());
                }
                _ => {}
            }
        }

        if self.cancel_flag.load(Ordering::Relaxed) || !self.is_running.load(Ordering::Relaxed) {
            let _ = self.tx.send(format!("  ⚠️ 已取消当前文件: {}", Path::new(docx_path).file_name().unwrap().to_string_lossy()));
            return false;
        }

        let xml = new_doc.build();
        match fs::File::create(output_path) {
            Ok(mut f) => {
                if let Err(e) = xml.pack(&mut f) {
                    let _ = self.tx.send(format!("  ❌ 写入文件失败: {}", e));
                    false
                } else {
                    let _ = self.tx.send(format!("  ✅ 已保存: {}", output_path));
                    true
                }
            }
            Err(e) => {
                let _ = self.tx.send(format!("  ❌ 创建文件失败: {}", e));
                false
            }
        }
    }
}
