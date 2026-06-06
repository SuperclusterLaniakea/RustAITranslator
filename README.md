# 文档批量翻译工具 - 本地 AI 版

一个基于 Rust + egui 的桌面应用，利用本地运行的 **LM Studio** API 对 PDF 和 Word（.docx）文件进行高质量中英翻译，**无需联网，数据完全保存在本地**。

## 功能特性

- 🔒 **完全本地**  
  翻译引擎由本地 LM Studio 提供，全程不依赖外部 API，保护文档隐私。

- 📄 **PDF 翻译**  
  自动提取 PDF 文本内容（保留换行结构），翻译后输出为 `.docx` 文档。同时会将 PDF 中的图片提取到临时目录。

- 📝 **Word 翻译**  
  处理 `.docx` 文件，保留原有段落格式、表格和大部分样式，仅替换文本内容为翻译结果。

- 🧠 **智能翻译规则**  
  专业术语、产品名、人名等保持原样不翻译，输出排版干净，无需额外整理。

- 🎛️ **批量处理 & 控制**  
  支持批量扫描文件夹内所有 PDF/Word，实时显示进度，随时**暂停/继续**、**跳过当前文件**或**停止整个任务**。

- 🖥️ **简洁 GUI**  
  基于 `egui` 的图形界面，支持浏览选择目录、自定义输出前缀、实时日志窗口，操作直观。

## 系统要求

- **操作系统**：Windows（64 位），当前构建脚本针对 Windows。
- **LM Studio**：已下载模型并开启本地服务器（默认 `http://localhost:1234/v1`）。
- **pdfium.dll**：PDF 处理所需动态库（构建脚本已包含自动下载）。

## 快速开始

### 1. 安装并配置 LM Studio

1. 下载并安装 [LM Studio](https://lmstudio.ai/)。
2. 加载一个适合中英翻译的模型（如 Qwen、ChatGLM 等）。
3. 在 LM Studio 的 **Local Server** 标签页中启动服务器（默认端口 1234）。

### 2. 下载或编译程序

#### 直接使用编译好的程序（如有）
将 `doc_translator.exe` 和 `pdfium.dll` 放在同一目录下，双击运行。

#### 从源码编译（Windows PowerShell）

```powershell
# 克隆项目（此处假设您已获取整个脚本）
# 运行 build_final12.ps1 脚本，该脚本会：
#   1. 创建项目结构
#   2. 编译 release 版本
#   3. 自动下载 pdfium.dll 到 target/release/

.\build_final12.ps1
```

编译成功后，可执行文件位于 `doc_translator_final12/target/release/doc_translator.exe`。

**注意**：首次编译需要安装 [Rust](https://www.rust-lang.org/) 工具链。

### 3. 使用

1. 启动 `doc_translator.exe`。
2. 在界面中设置：
   - **输入目录**：包含待翻译 PDF/Word 的文件夹。
   - **输出目录**（可选）：翻译后文档的保存位置（留空则保存在原文件所在目录）。
   - **文件名前缀**：默认 `CN_`，例如 `CN_report.docx`。
   - **API 地址**：LM Studio 的服务器地址，默认 `http://localhost:1234/v1`。
   - **模型**：LM Studio 中加载的模型标识，通常为 `local-model`。
3. 点击 **测试 API** 确认连接。
4. 点击 **开始翻译**，观察日志窗口的输出和进度条。

## 注意事项

- **LM Studio 务必正在运行**：所有翻译请求都发往本地 LM Studio，如果服务未启动，程序会提示连接失败。
- **API 地址及模型**：请根据 LM Studio 实际显示的地址和模型标识填写，通常默认即可。
- **PDF 依赖**：程序启动目录必须包含 `pdfium.dll`，否则 PDF 处理会失败。构建脚本会自动下载，若失败请手动从 [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) 下载匹配版本。
- **文档格式**：
  - Word 处理保留段落属性和表格，但复杂格式（如页眉页脚、SmartArt 等）可能不会翻译。
  - PDF 输出统一为 `.docx` 格式，图片会被提取但不会嵌入最终文档（可查看临时目录）。
- **翻译质量**：依赖于所选本地模型的能力，建议使用针对中英翻译优化过的模型。

## 开发信息

- 框架：`eframe` / `egui` 0.27.2
- 翻译器：通过 `reqwest` 调用 LM Studio 的 `/chat/completions` 端点
- PDF 解析：`pdfium-render` 0.8
- Word 处理：`docx-rs` 0.4

## 许可证

本项目采用 MIT 许可证。请自由使用、修改和分发。
