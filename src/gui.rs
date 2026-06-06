use crate::worker::{TranslationWorker, WorkerConfig, WorkerMessage};
use eframe::egui;
use std::sync::mpsc;
use std::thread;

pub struct TranslatorApp {
    input_dir: String,
    output_dir: String,
    prefix: String,
    api_url: String,
    model: String,
    log_text: String,
    progress_value: f32,
    file_status_text: String,
    is_processing: bool,
    worker_handle: Option<TranslationWorker>,
    rx: Option<mpsc::Receiver<WorkerMessage>>,
    start_btn_enabled: bool,
    pause_btn_enabled: bool,
    resume_btn_enabled: bool,
    cancel_file_btn_enabled: bool,
    stop_btn_enabled: bool,
    testing_api: bool,
    test_result_rx: Option<mpsc::Receiver<String>>,
}

impl Default for TranslatorApp {
    fn default() -> Self {
        Self {
            input_dir: r"F:\Fanyi".to_string(),
            output_dir: String::new(),
            prefix: "CN_".to_string(),
            api_url: "http://localhost:1234/v1".to_string(),
            model: "local-model".to_string(),
            log_text: String::new(),
            progress_value: 0.0,
            file_status_text: "已处理: 0 / 0 文件".to_string(),
            is_processing: false,
            worker_handle: None,
            rx: None,
            start_btn_enabled: true,
            pause_btn_enabled: false,
            resume_btn_enabled: false,
            cancel_file_btn_enabled: false,
            stop_btn_enabled: false,
            testing_api: false,
            test_result_rx: None,
        }
    }
}

impl eframe::App for TranslatorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.test_result_rx {
            if let Ok(result) = rx.try_recv() {
                self.log_text.push_str(&format!("{}\n", result));
                self.testing_api = false;
                self.test_result_rx = None;
            }
        }

        let mut finished = false;
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    WorkerMessage::Log(text) => {
                        self.log_text.push_str(&format!("{}\n", text));
                    }
                    WorkerMessage::Progress(p) => {
                        self.progress_value = p as f32 / 100.0;
                    }
                    WorkerMessage::FileStatus(curr, total) => {
                        self.file_status_text = format!("已处理: {} / {} 文件", curr, total);
                    }
                    WorkerMessage::Finished => {
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.is_processing = false;
            self.start_btn_enabled = true;
            self.pause_btn_enabled = false;
            self.resume_btn_enabled = false;
            self.cancel_file_btn_enabled = false;
            self.stop_btn_enabled = false;
            self.progress_value = 0.0;
            self.worker_handle = None;
            self.rx = None;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("文档批量翻译工具 - 本地 AI 版");
            ui.horizontal(|ui| {
                ui.label("输入目录:");
                ui.text_edit_singleline(&mut self.input_dir);
                if ui.button("浏览...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.input_dir = path.display().to_string();
                    }
                }
                if ui.button("打开输入目录").clicked() {
                    let _ = std::process::Command::new("explorer").arg(&self.input_dir).spawn();
                }
            });
            ui.horizontal(|ui| {
                ui.label("输出目录:");
                ui.text_edit_singleline(&mut self.output_dir);
                if ui.button("浏览...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.output_dir = path.display().to_string();
                    }
                }
                if !self.output_dir.is_empty() && ui.button("打开输出目录").clicked() {
                    let _ = std::process::Command::new("explorer").arg(&self.output_dir).spawn();
                }
                ui.label("(留空则保存到源文件目录)");
            });
            ui.horizontal(|ui| {
                ui.label("文件名前缀:");
                ui.text_edit_singleline(&mut self.prefix);
            });
            ui.horizontal(|ui| {
                ui.label("API 地址:");
                ui.text_edit_singleline(&mut self.api_url);
                ui.label("模型:");
                ui.text_edit_singleline(&mut self.model);
            });
            ui.separator();

            ui.horizontal(|ui| {
                if ui.add_enabled(self.start_btn_enabled && !self.testing_api, egui::Button::new("开始翻译")).clicked() {
                    self.start_translation();
                }
                if ui.add_enabled(self.pause_btn_enabled, egui::Button::new("暂停")).clicked() {
                    if let Some(w) = &self.worker_handle {
                        w.pause();
                        self.pause_btn_enabled = false;
                        self.resume_btn_enabled = true;
                        self.log_text.push_str("⏸️ 任务已暂停\n");
                    }
                }
                if ui.add_enabled(self.resume_btn_enabled, egui::Button::new("继续")).clicked() {
                    if let Some(w) = &self.worker_handle {
                        w.resume();
                        self.pause_btn_enabled = true;
                        self.resume_btn_enabled = false;
                        self.log_text.push_str("▶️ 任务已继续\n");
                    }
                }
                if ui.add_enabled(self.cancel_file_btn_enabled, egui::Button::new("取消当前文件")).clicked() {
                    if let Some(w) = &self.worker_handle {
                        w.cancel_current_file();
                        self.log_text.push_str("🛑 正在取消当前文件...\n");
                    }
                }
                if ui.add_enabled(self.stop_btn_enabled, egui::Button::new("停止任务")).clicked() {
                    if let Some(w) = &self.worker_handle {
                        w.stop();
                        self.stop_btn_enabled = false;
                        self.cancel_file_btn_enabled = false;
                        self.log_text.push_str("⚠️ 正在停止任务...\n");
                    }
                }
                if ui.button("清空日志").clicked() {
                    self.log_text.clear();
                }
            });

            ui.horizontal(|ui| {
                if ui.add_enabled(!self.testing_api && !self.is_processing, egui::Button::new("测试 API")).clicked() {
                    self.test_api();
                }
                if self.testing_api {
                    ui.label("正在测试...");
                }
                if ui.button("扫描文件").clicked() {
                    let (pdfs, words) = {
                        let dir = &self.input_dir;
                        let mut pdfs = Vec::new();
                        let mut words = Vec::new();
                        if let Ok(entries) = std::fs::read_dir(dir) {
                            for entry in entries.flatten() {
                                let path = entry.path();
                                if path.is_file() {
                                    if let Some(ext) = path.extension() {
                                        match ext.to_str().unwrap().to_lowercase().as_str() {
                                            "pdf" => pdfs.push(path),
                                            "docx" | "doc" => words.push(path),
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                        (pdfs, words)
                    };
                    self.log_text.push_str(&format!("📊 找到 {} 个 PDF, {} 个 Word 文件\n", pdfs.len(), words.len()));
                }
            });

            ui.horizontal(|ui| {
                ui.label(&self.file_status_text);
                ui.add(egui::ProgressBar::new(self.progress_value).show_percentage());
            });

            ui.separator();
            ui.label("运行日志:");
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(300.0)
                .show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut self.log_text)
                        .desired_width(f32::INFINITY)
                        .desired_rows(10)
                        .font(egui::TextStyle::Body));
                });
        });
    }
}

impl TranslatorApp {
    fn start_translation(&mut self) {
        if self.input_dir.trim().is_empty() || self.api_url.trim().is_empty() {
            self.log_text.push_str("❌ 请输入有效的输入目录和 API 地址\n");
            return;
        }

        self.is_processing = true;
        self.start_btn_enabled = false;
        self.pause_btn_enabled = true;
        self.resume_btn_enabled = false;
        self.cancel_file_btn_enabled = true;
        self.stop_btn_enabled = true;
        self.progress_value = 0.0;
        self.log_text.push_str("🚀 开始翻译任务...\n");

        let config = WorkerConfig {
            input_dir: self.input_dir.trim().to_string(),
            output_dir: if self.output_dir.trim().is_empty() { None } else { Some(self.output_dir.trim().to_string()) },
            prefix: if self.prefix.trim().is_empty() { "CN_".to_string() } else { self.prefix.trim().to_string() },
            api_url: self.api_url.trim().to_string(),
            model: if self.model.trim().is_empty() { "local-model".to_string() } else { self.model.trim().to_string() },
        };

        let (tx, rx) = mpsc::channel();
        let worker = TranslationWorker::new(config, tx);
        worker.start();
        self.worker_handle = Some(worker);
        self.rx = Some(rx);
    }

    fn test_api(&mut self) {
        let api_url = self.api_url.trim().to_string();
        if api_url.is_empty() {
            self.log_text.push_str("❌ API 地址为空\n");
            return;
        }
        self.testing_api = true;
        self.log_text.push_str("🔍 正在测试 API 连接...\n");

        let (tx, rx) = mpsc::channel();
        self.test_result_rx = Some(rx);

        thread::spawn(move || {
            let url = format!("{}/models", api_url);
            let result = match reqwest::blocking::get(&url) {
                Ok(resp) => {
                    if resp.status().is_success() {
                        "✅ API 连接成功！".to_string()
                    } else {
                        format!("❌ API 连接失败: HTTP {}", resp.status())
                    }
                }
                Err(e) => format!("❌ API 连接失败: {}", e),
            };
            let _ = tx.send(result);
        });
    }
}
