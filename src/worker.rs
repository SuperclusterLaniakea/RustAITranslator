use crate::translator::LMStudioTranslator;
use crate::pdf_processor::PDFProcessor;
use crate::word_processor::WordProcessor;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;

pub enum WorkerMessage {
    Log(String),
    Progress(i32),
    FileStatus(usize, usize),
    Finished,
}

pub struct TranslationWorker {
    config: WorkerConfig,
    tx: mpsc::Sender<WorkerMessage>,
    is_running: Arc<AtomicBool>,
    is_paused: Arc<AtomicBool>,
    cancel_current: Arc<AtomicBool>,
}

pub struct WorkerConfig {
    pub input_dir: String,
    pub output_dir: Option<String>,
    pub prefix: String,
    pub api_url: String,
    pub model: String,
}

impl TranslationWorker {
    pub fn new(config: WorkerConfig, tx: mpsc::Sender<WorkerMessage>) -> Self {
        TranslationWorker {
            config,
            tx,
            is_running: Arc::new(AtomicBool::new(true)),
            is_paused: Arc::new(AtomicBool::new(false)),
            cancel_current: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&self) {
        let tx = self.tx.clone();
        let is_running = self.is_running.clone();
        let is_paused = self.is_paused.clone();
        let cancel_current = self.cancel_current.clone();
        let config = WorkerConfig {
            input_dir: self.config.input_dir.clone(),
            output_dir: self.config.output_dir.clone(),
            prefix: self.config.prefix.clone(),
            api_url: self.config.api_url.clone(),
            model: self.config.model.clone(),
        };

        thread::spawn(move || {
            Self::run(config, tx, is_running, is_paused, cancel_current);
        });
    }

    fn run(
        config: WorkerConfig,
        tx: mpsc::Sender<WorkerMessage>,
        is_running: Arc<AtomicBool>,
        is_paused: Arc<AtomicBool>,
        cancel_current: Arc<AtomicBool>,
    ) {
        let log = |msg: &str| {
            let _ = tx.send(WorkerMessage::Log(msg.to_string()));
        };
        let progress = |p: i32| {
            let _ = tx.send(WorkerMessage::Progress(p));
        };
        let file_status = |c: usize, t: usize| {
            let _ = tx.send(WorkerMessage::FileStatus(c, t));
        };

        log("🔗 测试 LM Studio 连接...");
        let url = format!("{}/models", config.api_url);
        match reqwest::blocking::get(&url) {
            Ok(resp) => {
                if resp.status().is_success() {
                    log("✅ LM Studio 连接成功！");
                } else {
                    log(&format!("❌ LM Studio 连接失败: HTTP {}", resp.status()));
                    log("请确保 LM Studio 已启动，本地服务器已开启");
                    let _ = tx.send(WorkerMessage::Finished);
                    return;
                }
            }
            Err(e) => {
                log(&format!("❌ LM Studio 连接失败: {}", e));
                log("请确保 LM Studio 已启动，本地服务器已开启");
                let _ = tx.send(WorkerMessage::Finished);
                return;
            }
        }

        log(&format!("🔍 正在扫描目录: {}", config.input_dir));
        let (pdf_files, word_files) = find_files(&config.input_dir);
        let total_files = pdf_files.len() + word_files.len();
        log(&format!("📊 找到 {} 个 PDF 文件, {} 个 Word 文件", pdf_files.len(), word_files.len()));

        if total_files == 0 {
            log("❌ 未找到任何可处理的文件");
            let _ = tx.send(WorkerMessage::Finished);
            return;
        }

        file_status(0, total_files);

        let (proc_tx, proc_rx) = mpsc::channel::<String>();
        let forward_tx = tx.clone();
        thread::spawn(move || {
            for msg in proc_rx {
                if msg.starts_with("PROGRESS:") {
                    if let Ok(p) = msg[9..].parse::<i32>() {
                        let _ = forward_tx.send(WorkerMessage::Progress(p));
                    }
                } else {
                    let _ = forward_tx.send(WorkerMessage::Log(msg));
                }
            }
        });

        let pdf_processor = PDFProcessor {
            translator: LMStudioTranslator::new(&config.api_url, &config.model),
            tx: proc_tx.clone(),
            cancel_flag: cancel_current.clone(),
            pause_flag: is_paused.clone(),
            is_running: is_running.clone(),
        };
        let word_processor = WordProcessor {
            translator: LMStudioTranslator::new(&config.api_url, &config.model),
            tx: proc_tx.clone(),
            cancel_flag: cancel_current.clone(),
            pause_flag: is_paused.clone(),
            is_running: is_running.clone(),
        };

        let temp_dir = tempfile::tempdir().unwrap();
        let temp_base = temp_dir.path().to_path_buf();
        let mut success = 0;
        let mut fail = 0;
        let mut processed = 0;

        for pdf_path in &pdf_files {
            if !is_running.load(Ordering::Relaxed) { break; }
            cancel_current.store(false, Ordering::Relaxed);
            log(&format!("\n[{}/{}] 处理 PDF: {}", processed + 1, pdf_files.len(), Path::new(pdf_path).file_name().unwrap().to_string_lossy()));
            file_status(processed, total_files);
            let output_path = get_output_path(pdf_path, &config.output_dir, &config.prefix);
            let file_temp = temp_base.join(format!("pdf_{}", processed));
            fs::create_dir_all(&file_temp).ok();

            while is_paused.load(Ordering::Relaxed) && is_running.load(Ordering::Relaxed) {
                thread::sleep(std::time::Duration::from_millis(100));
            }
            if !is_running.load(Ordering::Relaxed) { break; }
            if pdf_processor.process(pdf_path, &output_path, &file_temp) {
                success += 1;
            } else {
                fail += 1;
            }
            processed += 1;
            progress(0);
        }

        for word_path in &word_files {
            if !is_running.load(Ordering::Relaxed) { break; }
            cancel_current.store(false, Ordering::Relaxed);
            let idx = processed - pdf_files.len() + 1;
            log(&format!("\n[{}/{}] 处理 Word: {}", idx, word_files.len(), Path::new(word_path).file_name().unwrap().to_string_lossy()));
            file_status(processed, total_files);
            let output_path = get_output_path(word_path, &config.output_dir, &config.prefix);
            let file_temp = temp_base.join(format!("word_{}", processed));
            fs::create_dir_all(&file_temp).ok();

            while is_paused.load(Ordering::Relaxed) && is_running.load(Ordering::Relaxed) {
                thread::sleep(std::time::Duration::from_millis(100));
            }
            if !is_running.load(Ordering::Relaxed) { break; }
            if word_processor.process(word_path, &output_path, &file_temp) {
                success += 1;
            } else {
                fail += 1;
            }
            processed += 1;
            progress(0);
        }

        file_status(processed, total_files);
        drop(proc_tx);
        let _ = temp_dir.close();
        log(&format!("\n{}", "=".repeat(50)));
        log(&format!("📊 处理完成！成功: {}, 失败: {}", success, fail));
        let _ = tx.send(WorkerMessage::Finished);
    }
}

fn find_files(dir: &str) -> (Vec<String>, Vec<String>) {
    let mut pdfs = Vec::new();
    let mut words = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension() {
                    match ext.to_str().unwrap().to_lowercase().as_str() {
                        "pdf" => pdfs.push(path.to_string_lossy().to_string()),
                        "docx" | "doc" => words.push(path.to_string_lossy().to_string()),
                        _ => {}
                    }
                }
            }
        }
    }
    (pdfs, words)
}

fn get_output_path(input: &str, output_dir: &Option<String>, prefix: &str) -> String {
    let input_path = Path::new(input);
    let stem = input_path.file_stem().unwrap().to_string_lossy();
    let name = format!("{}{}.docx", prefix, stem);
    if let Some(od) = output_dir {
        let out_dir = Path::new(od);
        fs::create_dir_all(out_dir).ok();
        out_dir.join(name).to_string_lossy().to_string()
    } else {
        input_path.parent().unwrap().join(name).to_string_lossy().to_string()
    }
}

impl TranslationWorker {
    pub fn pause(&self) { self.is_paused.store(true, Ordering::Relaxed); }
    pub fn resume(&self) { self.is_paused.store(false, Ordering::Relaxed); }
    pub fn cancel_current_file(&self) { self.cancel_current.store(true, Ordering::Relaxed); }
    pub fn stop(&self) {
        self.is_running.store(false, Ordering::Relaxed);
        self.is_paused.store(false, Ordering::Relaxed);
    }
}
