# YouGerm 前端技术栈与组件视觉规范（original_style_1022.md）

> 2026-10-22 整理。技术栈来自 package.json 与各文件实际用法，视觉参数全部取自 `style.css` 与 19 个组件的真实源码，非凭印象。

## 一、前端技术栈

- 框架 Vue 3.5（Composition API + `<script setup lang="ts">` 单文件组件），全项目 TypeScript
- 构建 Vite 8 + @vitejs/plugin-vue；类型门禁 `vue-tsc --noEmit` 通过后才打包
- 样式 Tailwind CSS v4（@tailwindcss/vite 插件，`@import "tailwindcss"` 引入；自定义类放 `@layer components`，保证工具类可覆盖）+ 组件内 scoped CSS
- 状态管理 Pinia 4（userStore / featureStore / growthStore / testStore）
- 路由 Vue Router 4（登录、功能选择、工作区首页、各练习页、词库地图、设置等约 20 条路由）
- 国际化 vue-i18n 9，三语言包 zh-CN / en / de，语言偏好存 localStorage（键 `yougerm.lang`）
- UI 库 naive-ui 2.45，仅轻量使用离散 API（message 提示条、dialog 确认框），界面主体全部自绘
- 桌面容器 Tauri 2：前端经 @tauri-apps/api 的 invoke 调 Rust 命令（发音、题库、SRS 等），另用 plugin-opener
- 字体栈 `"Segoe UI", "Microsoft YaHei", system-ui`；数字读数用 tabular-nums / 等宽字体
- 自研工具层：tts.ts（三语发音降级链）、wordColor.ts（同值同色调色板）、season.ts（月份主题）、voiceSfx.ts（音效）、time.ts（毫秒格式化）

## 二、全局视觉基底（style.css）

- 页面背景：底色 #f7fafd，叠加 24px 间距蓝色细点阵 rgba(37,99,235,0.07) + 蓝→白→浅绿 160° 浅渐变，fixed 附着；页面根容器不允许再铺不透明底色
- 词性三色（全站铁律）：der 红 #e5484d、die 蓝 #3b82f6、das 绿 #22a06b（CSS 变量 --gender-*，实心类 .yg-gender-der/die/das）
- .yg-card 卡片：圆角 16px、半透白底 rgba(255,255,255,0.88)、边框 #e8edf5、阴影 0 6px 20px slate/7%，hover 阴影加深
- .yg-press 交互反馈：hover 上浮 2px、按下 scale(0.97)
- .yg-pill 胶囊：全圆角、白底、边框 #dbe3ee、字色 #475569、0.85rem；hover 蓝边蓝字浅蓝底；--danger 变体玫红 #f43f5e 实底白字
- .yg-action 并列大按钮：等高 42px、flex-1 等宽、全圆角；primary 翠绿 #10b981 白字带光晕，ghost 白底红字（危险操作）
- .yg-brand 品牌字：800 字重，蓝→紫→青 92° 渐变（#2563eb→#7c3aed→#06b6d4）裁切到文字
- .yg-form-pill 信息胶囊浅底三档：der #fdeced/#c2333a、die #e9f2fe/#2563b0、das #e6f6ed/#177a4d，各配同系描边
- .yg-chip 判分色块：浅灰底 #f8fafc + 彩色边框；--ok 绿边 #bbf7d0 + 18px 翠绿圆徽 ✓，--bad 粉边 #fbcfe8 + 粉圆徽 ✗
- .yg-mistake-badge 错题徽记：26px 紫罗兰 #8b5cf6 圆形白字（与三色均区分）
- .yg-timer-dot：10px 蓝色呼吸圆点（1s pulse 扩散光晕）

## 三、组件逐个说明

### BrandMark.vue（品牌徽标）
所有页面左上角 + 登录页共用。圆角方形（半径 = 边长 28%），默认 36px、页头 34px、登录页 46px。深色斜渐变底 #334155→#1e293b→#0f172a，中央白色 800 字重大写字母 "Y"（字号约边长 60%）。dots 变体在底部 11% 处横排 der红/die蓝/das绿三枚 5px 小圆点（深色细描边），字母上移 10% 让位。表面 150° 白色玻璃高光 + 1.5px 内白描边 + 投影。原德国三色旗已退役（2026-10-22 用户要求）；应用窗口/任务栏图标（src-tauri/icons，make_brand_icon.ps1 生成）与之同款。

### LangPicker.vue（语言切换器）
首页/功能选择页头部、登录页右上角（fixed 14px/14px、z-30）。yg-pill 同款白底胶囊容器（padding 4px 8px），内部横排三枚分段按钮：中/EN/DE，单格约 26×24px、圆角 8px、12px 粗体。未选中灰字 #94a3b8、hover 浅灰底；当前语言彩色底白字（中=红 #dc2626、EN=蓝 #2563eb、DE=金 #d97706），点击即切换。无下拉弹层（旧下拉版因遮挡鲸鱼 hero 且弹层交互不可靠已废弃；禁国旗 emoji，Windows 渲染成字母方块）。

### UsageChip.vue（使用时长倒计时）
小号胶囊，text-xs 半粗、等宽数字、1px 边框。常态紫罗兰浅底（bg-violet-50 / violet-700），剩余 ≤5 分钟转警示红（bg-red-50 / red-600），前缀 ⏱；仅普通账号显示。

### AnimalDecor.vue（全局装饰层）
fixed 全屏、z-index -1、pointer-events none。SVG 线稿风（stroke 2.5~3、圆头圆角、整层透明度 0.16）：左下鲸鱼 168px #38bdf8（9s 漂浮）、左上小鱼 76px #22d3ee、右上飞鸟两只 86/54px #60a5fa/#818cf8（飞行动画）、右下云 120px #94a3b8、左爱心 44px #fb7185、底部星 38px #fbbf24、瓢虫 52px #f472b6。prefers-reduced-motion 时静止。

### SeasonDecor.vue（季节叠层，挂在 AnimalDecor 内）
按月份切换：秋 10 片枫叶线稿（橙红系五色）飘落；冬 16 片六出雪花（#93c5fd/#bfdbfe）飘落，12 月追加绿圣诞树 40px 与红盒金结礼物 34px；夏 9 个气泡上升；春 6 枚双色波浪纹彩蛋（粉/蓝/紫/金/绿，±6° 摇摆）+ 两株绿新芽。粒子 12~24px、透明度 0.45~0.55，索引伪随机分布左位/时长/负延迟。

### AquariumStrip.vue（首页水族缸）
标题行 🫧 + 解锁数。缸体高 96px、圆角 16px、天蓝渐变水体（#e0f2fe→#bae6fd→#7dd3fc）、内阴影 + 浅蓝边框；底部 10px 米色底砂、三株 🌿🪸、三枚白色半透气泡循环上升。每掌握 20 词解锁一只 emoji 小动物（🐬🦆🐢🐙🦀🐠🦑🦈🦭 封顶 12），字号 20~28px，上中下三泳道，16~30s 匀速横渡、奇数只镜像反向、叠加 ±9px 浮沉；整层不拦截点击。

### 鲸鱼家族（同一只鲸鱼三个尺寸档，形态随成长档案 0~3 进化）

- WhaleSpeaker.vue（卡内点读鲸）：SVG 210×150 视口，显示宽 160px（≥640px 屏 184px）× 成长体型加成（最多 +20%）。0 阶蓝鲸（身 #38bdf8、尾 #0ea5e9、肚 #e0f2fe、墨线 #075985）；2 阶金鲸（渐变 #fde68a→#f59e0b、墨线 #b45309）；3 阶彩虹鲸（粉→金→绿→蓝→紫横渐变、尾靛 #818cf8）。1 阶起 14s 慢转金色虚线光环；2 阶起 ✦ 星闪烁；冬季（11~2 月）围围巾（蓝鲸绿 #16a34a / 金鲸红 #dc2626）。全身可点朗读，hover 1.03 / active 0.96；发音中肚子 0.6s 脉动、水柱 scaleY 跳动、紫 ♪♫ 上浮。
- HomeWhale.vue（功能选择页大鲸 hero）：同套配色，宽 240px、天蓝 drop-shadow、3.4s 轻漂浮；点击吐泡泡时鼓身（scale 1.08），hover 暂停漂浮并 1.04，无黑色焦点框。
- WordBubble.vue（鲸鱼吐出的单词泡泡）：宽 280px、圆角 32px，白 92% 半透底 + 2px #bae6fd 描边 + 天蓝光晕与内发光；左上 -18° 白高光弧。主词胶囊蓝渐变（135° #38bdf8→#2563eb）白字 1.4rem/800、圆角 16px；下排小胶囊：音标靛浅底、词性紫罗兰浅底、名词冠词实心三色、中义蓝浅底、定义青浅底。右下 14px/8px 尾泡指向鲸鱼喷口；0.45s 弹性冒出 → 2.6s 轻浮，4 秒后上浮 26px 缩小淡出。

### CapsuleModal.vue（时间胶囊拆封弹窗）
全屏遮罩 slate-900/55 + 背景模糊，居中 yg-card 最大宽 448px。未拆：150×96 蓝鲸衔金胶囊 SVG（胶囊 #fbbf24/#b45309、1.4s 呼吸放大；鲸鱼 2.6s 浮动摆动）+ 琥珀 #f59e0b 圆角 12px「✂️拆开」白字按钮。已拆：💌 大字 emoji + 信纸质感块（米黄渐变 #fffbeb→#fef3c7、#fde68a 边框、圆角 12px、最高 256px 内滚）；多封按序「拆开下一封」。

### ContentCard.vue（单词内容卡）
yg-card，常规 p-4/6、分栏紧凑 p-3/4。单词行居左成组：学习模式最前端词性实心重点胶囊（三色白字、px-4 py-1 全圆角、text-lg~xl extrabold、投影）→ 单词 800 字重 slate-800（普通 3xl/4xl，分栏 2xl/3xl）→ 音标靛蓝浅底大胶囊（bg-indigo-50 / indigo-700、text-xl~2xl、等宽数字）→ 点读鲸鱼。中义蓝浅底胶囊、定义青浅底。分组字段：小号大写灰标签 + 胶囊云；number/conjugation/degree 组启用「同值同色」（amber/sky/violet/emerald/rose 五色浅底-100/字-800/边-300 轮派，出现 ≥2 次的值才着色，其余中性 slate）。例句块琥珀卡（bg-amber-50、border amber-200、圆角 12px）：德文粗体、音标靛、中蓝、英青。动词分栏：左 9fr 右 11fr，变位表移右列。测试模式防泄露：含义/例句揭晓后显示，结构比较组常显（阴阳题的 number 组除外）。

### ConjugationTable.vue（动词变位对比表）
三列（人称/现在时/过去时，表头 11px 大写灰字）× 五人称行（ich / du / er,sie,es / ihr / wir,sie,Sie）。单元格为圆角 8px 描边色块撑满列宽，10 值统一「同值同色」；空值 40% 透明占位。

### GenderOptions.vue（选冠词三按钮）
三等宽列 gap 12px；按钮 py-5、圆角 12px、白字 20px 粗体、实心三色（der红/die蓝/das绿）。揭晓后正确答案 4px 翠绿 ring + 2px offset，错选红 ring + 70% 淡出，其余 40% 淡出。

### MeaningOptions.vue（选含义三按钮）
白底 2px slate-200 边框、圆角 12px、最小高 64px；居中两行：英文义 16px 粗体深灰、中文义 12px 蓝。判分 ring 逻辑同上。

### ModuleSelect.vue（自选模块多选）
顶部提示小灰字 + 通栏检索框（圆角 8px、白底浅边、聚焦蓝 ring）；模块胶囊云 flex-wrap：全圆角边框小按钮，未选白底深灰字、已选实心蓝 #2563eb 白字，名称后括注词数（70% 透明度）。

### ListenScopePicker.vue（听力/听写/闪卡选围闸门）
两屏三段式。第一屏两张选块大卡（.yg-scope：白 92% 底、2px 边框、圆角 16px；左 🆕/✅ 图标 1.6rem + 右侧大号计数与标签——未听过青 #0d9488、已听过翠绿；hover 上浮、0 词禁用 45% 透明）+「↺一键重置」胶囊（naive dialog 确认）。第二屏 yg-card：顶部块标签 + 换块胶囊；范围三按钮（全部/自选/错题本，选中深灰 #334155 实底白字）；自选时内联 ModuleSelect，计数按块×模块实时刷新；开始按钮通栏圆角 12px 白字（听力/闪卡 teal-600、听写 orange-500），0 词禁用。

### Timer.vue（测试计时胶囊）
浅蓝底 #f0f7ff、1.5px #bfdbfe 边框、字色 #1d4ed8、全圆角。左侧 10px 蓝色呼吸点；读数 ⏱ hh:mm:ss.mmm 逐帧刷新（requestAnimationFrame + visibilitychange 补读），等宽数字锁 12 字符最小宽防抖动。确认后转灰静止（底 #f1f5f9、点不呼吸）+ 绿 ✔ 已停止标签。

### VoiceQuestion.vue（听力/听写题面）
纵列居中：WhaleSpeaker 可反复点听 → 音标常显小灰字 → 提示文案行（听写追加 🐢 慢速再听 yg-pill，playbackRate 0.65）→ 揭晓区（白 90%、圆角 16px、浅边、最大宽 576px：词形 20px 粗、音标小字、含义翠绿 16px）。

## 四、页面级视觉约定

- 页头统一：左 BrandMark + yg-brand「YouGerm」，右 UsageChip、LangPicker、用户名胶囊（24px 蓝色首字母圆徽）、⏻ 退出胶囊；白 80% 毛玻璃 + 下边框。
- 功能各有主色（featureStore 定义，词库地图点阵、模块 Tab 沿用）；首页模块卡 2~3 列 yg-card + .yg-module 微渐变叠色，每模块固定一档 Tailwind 深色实底（测试蓝-600、学习翠绿-600、复习青-600、听力teal-600、听写橙-500、闪卡青-500、消消乐粉-500、对战紫红-600、错题紫罗兰-500、排行榜琥珀-500、档案靛-500、地图天蓝-600、胶囊琥珀-600、导入石板-700、单词管理玫红-600）；到期数以 red-500 圆形角标（99+ 封顶）挂卡角。
- 词库地图点阵：浏览态四态——未学 slate-300、已学=功能主色、错题 red-500、今日复习 amber-400 呼吸；搜索态命中点亮功能主色、未命中普通灰 slate-200；hover 点放大 1.45 倍带白圈光晕。
- 动效统一：装饰层全部 pointer-events:none；全部动画尊重 prefers-reduced-motion；弹窗一律 slate-900/50+ 遮罩 + yg-card 居中。

## 五、各功能点的视觉变动（随交互推进切换的状态与配色）

### 登录 / 全局
- 登录页：46px Y 徽标 + yg-brand 渐变字标题；LangPicker 悬浮右上角；输入聚焦蓝 ring。
- UsageChip（普通账号）：常态紫罗兰浅底 → 剩余 ≤5 分钟整体转警示红底红字。
- 鲸鱼成长形态（全站三档共用）：0 阶蓝鲸 → 1 阶加 14s 慢转金色虚线光环 → 2 阶金鲸渐变 + ✦ 星闪烁 → 3 阶彩虹鲸五色横渐变 + 第三色彩星；体型随毕业错题数放大最多 +20%；冬季（11~2 月）加围巾（蓝鲸绿 / 金鲸红）。新进化时首页弹庆祝窗（🌈🌟✨ + 大鲸 + 蓝-600 按钮）并放海豚音。

### 功能选择页（菜单）
- HomeWhale：3.4s 上下漂浮待机，hover 暂停漂浮并 1.04；点击吐泡瞬间鼓身 scale 1.08。
- WordBubble：弹性冒出（0.45s cubic-bezier 回弹）→ 2.6s 循环轻浮 → 4 秒后上浮 26px 缩小淡出；名词追加冠词实心三色胶囊。
- 功能卡：选中态 feature 主色实底白字；未选白底深灰。

### 学习模式（ContentCard 主场景）
- 词性重点胶囊三色实心 + 全字段「同值同色」调色板轮派（仅出现 ≥2 次的值着色）；动词分栏左右 9fr/11fr。
- 自动发音按钮：关时 yg-pill 整体 50% 透明。
- 判分反馈：对=绿 chip ✓ + 海豚音，错=红 chip ✗ + 青蛙音 + 错题徽记（26px 紫罗兰圆）；换题小鸭音。
- 鲸鱼朗读联动：肚子 0.6s 脉动、水柱 scaleY 跳动、紫 ♪♫ 上浮。

### 测试模式 / 结果页
- Timer：走时蓝色 10px 呼吸点 + hh:mm:ss.mmm 逐帧刷新；确认计时停止后胶囊转灰底、点静止、加绿 ✔ 标签。
- 进度细条（h-1 gray-200 底）+ 判分 ring（正确翠绿 / 错误红 + 70%/40% 淡出）。
- ResultView：正确率 text-3xl（约 30px）粗体蓝-600 大字；逐题回放用 .yg-chip--ok（绿边+翠绿圆徽 ✓）与 .yg-chip--bad（粉边+粉圆徽 ✗）成对展示正确答案与曾选错答。

### 听力 / 听写
- 题面纵列：鲸鱼可反复点听；听写追加 🐢 慢速再听胶囊（playbackRate 0.65）；揭晓区白 90% 圆角 16px 卡（词形 20px 粗、含义翠绿）。
- 判分与音效同学习模式；选围闸门 ListenScopePicker 两屏（未听过青 / 已听过翠绿计数、0 词禁用 45% 透明）。

### 听力闪卡（FlashView）
- 答案未翻面显示 ❓❓❓ 灰字大号占位；翻面按钮深灰 slate-700 实底白字 🔄；结算即自动揭示。
- 每题固定倒计时（默认 2s 可调），超时未点「下一题」= 失败入闪卡错题本（判红 + 青蛙音）。

### 消消乐·词义配对（MemoryView）
- 4×4 卡阵 3D 翻牌：背面 slate 渐变（#f1f5f9→#e2e8f0、1.5px #cbd5e1 边），翻开 rotateY 180°（0.35s）显词面。
- 配对成功：停留翻开 + 绿光晕（边 #34d399、底 #ecfdf5）+ 鸭子音；失败：卡片左右抖动 ±5px 红态 + 青蛙音后翻回。
- 顶部配对计数 n/8、计时 mm:ss、个人最佳灰字提示；通关存档进「娱乐」榜（用时口径）。

### 卡牌对战（BattleView）
- 玩家血量 ❤️ 红心 ×n + 🖤 黑心补位（上限 3）；怪兽 HP 进度条按怪物配色、宽度 500ms 过渡。
- 答对=出牌攻击：怪兽受击抖动+闪白（key 重放入场动画 0.45s）+ 海豚音；答错=被反击掉血 + 青蛙音。
- 出牌进度细条 fuchsia-500；胜负结算窗；下一关/重试按钮 fuchsia-600 实底白字；5/10 关 BOSS 关。

### SRS 复习（ReviewView）
- 进度细条 cyan-500；答题主体复用测试组件与节奏（不计时不计分）；答对推进间隔、过 15 天档毕业（体型加成来源）；换题小鸭音。

### 词库地图（WordMapView）
- 右上角「共 N 词」= 全库合并总数（base⊕overlay）。
- 饼图总览：四段 conic-gradient（名词蓝/动词绿/形容词琥珀/特殊紫罗兰）+ 中心白洞显全库数；图例浅底色点。
- 模块 Tab：选中 feature 主色实底白字；搜索态未命中 Tab 40% 透明+grayscale。
- 点阵星空墙：浏览态四态（未学 slate-300 / 已学 feature 主色 / 错题 red-500 / 今日复习 amber-400 呼吸）；搜索态命中点亮主色、未命中 slate-200；hover 放大 1.45 倍白圈光晕；点词弹 ContentCard 完整卡。

### 时间胶囊（CapsuleView + CapsuleModal）
- 未拆封列表不泄露内容；拆封弹窗：150×96 蓝鲸衔金胶囊（胶囊 1.4s 呼吸放大、鲸鱼 2.6s 浮动）→ 琥珀「✂️ 拆开」按钮 → 已拆 💌 + 米黄信纸块（#fffbeb→#fef3c7、圆角 12px、内滚），拆封放海豚音。

### 错题本 / 排行榜 / 成长档案
- 错题本：左错选标记 26px 紫罗兰圆徽（主题色禁用红色，与 der红/die蓝/das绿均区分）。
- 排行榜：前三分 🥇🥈🥉 奖牌 emoji，其余数字名次；Tab 选中蓝-600 实底白字；表头灰底小写标签、数值等宽；测试榜按正确率、娱乐榜按用时（毫秒口径）。
- 成长档案：历史条记录正确率蓝-600 粗体、时长灰字；鲸鱼形态与体型即成长可视化。

### 季节皮肤（全年自动轮换，见 SeasonDecor）
- 秋枫叶飘落 / 冬雪花+12 月树与礼物 / 夏气泡上升 / 春彩蛋摇摆+新芽；叠加在固定 AnimalDecor 线稿层之上，粒子层不参与交互。

## 六、效果声音与语音体系

### 答题动物音效（voiceSfx.ts，Web Audio 振荡器合成，零音频素材）
- 总开关 soundOn（soundPref.ts，localStorage 键 yougerm.autosound，默认开）：一个开关同时控制动物音效与单词自动发音；关闭时页面 🔊 按钮 50% 透明并取消进行中的系统朗读；受浏览器自动播放策略约束（首次用户手势后才出声，suspended 自动 resume）。
- 答对 playCorrect = 海豚哨两声上扬：正弦波 700→2600Hz（0.14s）+ 1000→3200Hz（0.16s，隔 0.18s），清亮。
- 答错 playWrong = 青蛙两声低闷“嘎嘎”：方波 170→80Hz + 150→70Hz，经 480Hz 低通滤波。
- 下一题/配对成功 playNext = 小鸭两声短“嘎嘎”：锯齿波 520→300Hz + 470→260Hz，经 1100Hz 带通滤波。
- 触发点位：学习、测试（含前后导航换题）、复习、听写、闪卡、对战（攻击/受击）、消消乐（配对成功鸭/失败蛙）；首页鲸鱼进化庆祝与时间胶囊拆封播答对海豚音。吐泡泡本身无独立音效，伴随单词发音。

### 单词发音（tts.ts 三语降级链）
- 优先本地预渲染音频文件（voice_data，按 语言/引擎/词 命名），缺音降级：其余离线引擎 → 系统语音 speechSynthesis；引擎与音色按设置页“语言→发音体系→音色”配置生效。
- 视觉联动全部在鲸鱼身上：发音中水柱跳动、腹部脉动、音符上浮（WhaleSpeaker/HomeWhale 同款）；听写另有 0.65 倍速慢读按钮。
- 全局声音开关同样控制自动发音（登录用户学习/测试页共用）；管理员账号不受 30 分钟时长门禁，UsageChip 仅普通账号显示。

