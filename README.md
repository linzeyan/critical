# 臨界 Critical

在綠色計算紙上設計一座鋼桁架橋，再讓一台卡車開過去：哪根桿件受拉、哪根受壓、哪一根會先撐不住，全都看得到。

線上版：<https://linzeyan.github.io/critical/>（Chrome、Safari、Firefox；桌面版功能相同）

## 能做什麼

- **六個場地**：小溪、河谷、洪泛平原、雙跨、拱谷、斜張。每個場地有不同的地形、支承和可建範圍，造價壓到門檻以下拿兩顆、三顆星。
- **邊畫邊算**：每一筆修改都重新做靜力分析，依 AASHTO LRFD 檢核拉力與挫屈。結構不穩定時，畫面會播放它會怎麼變形，告訴你該補哪根斜桿。
- **載重測試**：卡車以時速 30 公里開過橋，在橋中央煞一次車，桿件顏色和粗細就是受力；可以拖曳卡車位置、調速度、放大變形。過不過關看規範檢核，垮不垮看動力學模擬：撐不住的桿件會先斷，接著整座橋垮下來；不合規範的橋也可能剛好沒垮，但拿不到星。
- **看懂為什麼**：點任何一根桿件，看它的挫屈曲線、影響線和應力比；點支承看反力。
- **爆破**：反過來玩。拿每個場地的參考橋當關卡，選小、中、大號炸藥放在桿件上，引爆後看它怎麼倒；有的關要整座倒下，有的關只要指定那一段掉下去。用的點數越少星越多。也可以炸自己設計的橋。
- **存檔與分享**：自動存檔，也可以另存多個版本。分享連結把整座橋壓縮進網址，對方打開就是你的設計。

## 操作

| 按鍵 | 動作 |
|---|---|
| `V` `J` `M` `E` | 選取／節點／桿件／擦除 |
| 拖曳 | 從節點拖到另一個點就畫出桿件；選取工具下拖曳移動節點、框選 |
| 滾輪、觸控板 | 平移；捏合或按住 ⌘ 縮放；空白鍵或中鍵拖曳也能平移 |
| `F` | 整座場地放進畫面 |
| `[` `]` | 斷面小一號／大一號（有選取桿件時一起換） |
| 方向鍵 | 微調選取的節點 |
| `Delete` | 刪除選取的東西 |
| `⌘Z` `⇧⌘Z` | 復原／重做 |
| `T` 或 `Enter` | 開始載重測試 |
| 測試中：空白鍵、`R`、方向鍵 | 播放暫停、重來、移動卡車 |
| `D` | 進入爆破 |
| 爆破中：點桿件、`[` `]` | 放上或拿掉炸藥、炸藥小一號／大一號 |
| `1` `2` | 收合／展開左邊工具列、右邊檢視器 |

## 桌面版

到 [Releases](https://github.com/linzeyan/critical/releases/latest) 下載，免安裝。桌面版有兩個，功能相同、擇一即可：

- **egui 版**（檔名開頭 `Critical`／`critical`）：和網頁版同一套介面。
- **gpui 版**（檔名開頭 `Critical-gpui`／`critical-gpui`）：用 [gpui](https://crates.io/crates/gpui) 畫的原生桌面介面；Windows 上用 DirectX 11，不需要 OpenGL。

| 平台 | 檔案 | 怎麼開 |
|---|---|---|
| macOS（Apple Silicon、Intel） | `Critical-<版本>-macos-universal.zip`、`Critical-gpui-<版本>-macos-universal.zip` | 解壓縮後把 .app 拖進「應用程式」；已通過 Apple 公證 |
| Windows | `critical-<版本>-windows-x64.exe`、`critical-gpui-<版本>-windows-x64.exe`，ARM 電腦用 `-arm64.exe` | 直接執行。檔案沒有程式碼簽章，出現「Windows 已保護您的電腦」時按「其他資訊」→「仍要執行」。egui 版需要支援 OpenGL 2.0 的顯示卡驅動：虛擬機、遠端桌面或沒有顯示卡驅動的電腦打不開，請改用 gpui 版或網頁版 |
| Linux | `Critical-<版本>-linux-x64.AppImage`、`Critical-gpui-<版本>-linux-x64.AppImage`，ARM 用 `-arm64.AppImage` | `chmod +x` 後執行 |

也可以從原始碼執行：

```sh
git clone https://github.com/linzeyan/critical.git
cd critical
make setup   # 需要 rustup 與 mise
make run        # egui 版
make run-gpui   # gpui 版
```

存檔放在 `$XDG_DATA_HOME/critical`（預設 `~/.local/share/critical`），macOS、Linux、Windows 都一樣，兩個桌面版共用同一份。網頁版存在瀏覽器的 localStorage。

## 自架網頁版

```sh
docker compose up -d --build   # http://localhost:8080；要換 port 用 PORT=9000
```

映像檔用跟 GitHub Pages 相同的方式建置網頁版，再交給 Caddy 提供。

## 開發

`make` 列出所有指令。常用的：

| 指令 | 做什麼 |
|---|---|
| `make run`、`make run-gpui` | 建置並啟動 egui 版、gpui 版 |
| `make serve` | 網頁版開發伺服器（http://127.0.0.1:8080） |
| `make check` | push 前跑：格式、clippy（含 wasm）、測試 |
| `make fonts` | 新增介面文字後重新裁切內嵌字型 |

程式分成三個 crate：`crates/core` 是不依賴介面的結構分析、場地、造價、分享格式、編輯狀態與畫面內容；`crates/app` 是 egui 介面，同一份程式碼編成桌面版和 WebAssembly；`crates/gpui` 是 gpui 桌面介面。

## 授權

程式碼採 Apache License 2.0（見 `LICENSE`）。內嵌字型 Noto Sans TC 與 JetBrains Mono 採 SIL Open Font License，授權文字在 `crates/app/assets/fonts/`。gpui 版內嵌的勾選圖示取自 [Lucide](https://lucide.dev)（ISC License，見 `crates/gpui/assets/icons/LICENSE`）。

## 贊助

贊助完全自願，不會解鎖任何功能。除了 Ko-fi，也可以用 [USDT 或 BTC](https://linzeyan.github.io/zh-tw/support/)。

<a href="https://ko-fi.com/C7A32D2NFU"><img height="36" src="https://storage.ko-fi.com/cdn/kofi6.png?v=6" alt="Buy Me a Coffee at ko-fi.com"></a>
