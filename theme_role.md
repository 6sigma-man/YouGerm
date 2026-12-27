任务：为 YouGerm 新增 7 套动漫主题皮肤（背景 + 动态元素 + 角色替换）
0. 执行前必读约束（硬性，不得破坏）
通读 original_style_1022.md，以下铁律必须遵守：

词性三色全站铁律：der 红 #e5484d、die 蓝 #3b82f6、das 绿 #22a06b。主题角色、装饰、按钮不得以这三色为主色；若角色配色与某色相近（如朱红/战衣红、蓝），必须用大面积其他主色平衡，并让角色周围留白，避免与词性胶囊混淆。

页面根容器不许铺不透明底色：主题背景走 ThemeDecor 装饰层（fixed、z-index:-1、pointer-events:none），不得给页面根加 background 实底；基底 #f7fafd 必须可见。

所有动画尊重 prefers-reduced-motion；装饰层一律 pointer-events:none。

角色尺寸严格沿用原鲸鱼尺寸（本次硬指标，见 §3.2），不得放大缩小。

角色交互契约不变：点击角色 = 朗读当前单词；发音中"脉动部位 + 出口跳动 + 音符上浮"反馈；hover 1.03 / active 0.96。

声音开关 soundOn、tts 降级链、判分 chip、Timer、yg-* 组件类全部不动。

新增代码用 <script setup lang="ts">，vue-tsc --noEmit 必须通过。

1. 主题体系（8 个主题，含原版）
新增 themeStore.ts（Pinia），管理当前主题，持久化到 localStorage（键 yougerm.theme，默认 whale）。

text
whale | fish | moon | castle | wind | name | dream | spider
ThemeConfig 结构：

ts
interface ThemeConfig {
  id: ThemeId
  label: { zh: string; en: string; de: string }
  bgGradient: string        // 主题基底渐变（半透，叠加在 #f7fafd 上）
  accent: string            // 主题强调色（避开三色）
  decorComponent: string    // 动态装饰层组件名
  character: {
    name: string
    viewBox: string         // 统一 "0 0 210 150"
    palette: string[]
    idleAnim: string
    speakAnim: string
    clickAnim: string
    spoutAnchor: { x: number; y: number } // 发声口坐标（viewBox 210×150 内），供 WordBubble 尾泡指向
  }
}
切换入口：设置页新增"主题皮肤"选择器（8 个胶囊，含 whale），切换即时全站生效、无需刷新，切换时播 playNext（小鸭音）。

2. 背景 + 动态元素（替换首页背景与元素）
新建 ThemeDecor.vue，与 AnimalDecor 并列挂载；whale 主题保留原 AnimalDecor，其余主题按 themeStore.id 渲染对应子组件。

主题	背景基调（半透）	动态元素（12~24px 粒子，透明度 0.16~0.55）	accent
fish 大鱼海棠	朱红→青绿→深蓝 160° 水墨渐变 + 土楼环形线稿	海棠花瓣飘落（朱红/粉金）、云海横移、锦鲤线稿游动、星空微光	朱红 #c0392b + 青绿 #1a7f6b
moon 秦时明月	青灰→墨黑→赭石渐变 + 远山剪影 + 竹叶	竹叶飘落、机关齿轮缓转（暗金）、飞鸟剪影、剑气细线	暗金 #b8860b + 青灰 #4a5a6a
castle 哈尔的移动城堡	柔青绿→淡蓝渐变 + 木构架小镇线稿	蒸汽白烟上升、铁皮齿轮、漂浮云朵、黄铜光点	黄铜 #c9a227 + 青绿 #5f9ea0
wind 起风了	高饱和蓝天→翠绿田野渐变 + 积云	纸飞机滑翔、云层流动、草浪起伏、阳伞飘	晴空蓝 #4a90d9 + 翠绿 #3cb371
name 你的名字。	暖橙→深紫黄昏渐变 + 彗星轨迹 + 结绳	彗星划痕、结绳流动、云海翻涌、流星碎光	暖橙 #ff8c42 + 深紫 #6a4c93
dream 寻梦环游记	深蓝夜空→万寿菊橘金渐变 + 垂直霓虹城市	万寿菊花瓣飘落、发光点上升、剪纸纹样、骷髅糖纹	万寿菊橘 #f28c28 + 霓虹紫 #8e44ad
spider 平行宇宙	霓虹紫→荧光粉→深黑撞色 + 印刷网点纹理	漫画网点闪动、墨线抖动、涂鸦喷溅、定格帧顿挫	霓虹紫 #9b59b6 + 荧光粉 #ff2d95
实现要点：粒子用索引伪随机分布左位/时长/负延迟（复用 SeasonDecor 写法）；装饰层 SVG 线稿风（stroke 2.5~3、圆头圆角）；可与 SeasonDecor 共存，季节层置顶不参与交互。

3. 角色替换（全站统一）
3.1 架构改法
新建 ThemeCharacter.vue，props：{ size: 'speaker' | 'home' | 'bubble', speaking: boolean, sizeBonus?: number }，按 themeStore.id 选择角色 SVG 子组件（characters/FishChar.vue、MoonChar.vue…），whale 走原鲸鱼。

WhaleSpeaker.vue、HomeWhale.vue、WordBubble.vue 改为壳组件：保留尺寸变量、点击朗读、hover/active、发音反馈的全部事件与逻辑，只把内部图形换成 ThemeCharacter。

3.2 角色尺寸硬指标（必须 1:1 复刻原鲸鱼）
所有角色统一 viewBox="0 0 210 150"（固定 7:5 比例，height: auto 等比）。

WhaleSpeaker（卡内点读）

普通视口（>640px）：宽 160px（高约 114px），width: var(--yg-whale-w, 160px)

窄视口（≤640px）：宽 184px（高约 131px），width: var(--yg-whale-w-sm, 184px)

成长体型加成 sizeBonus：运行时按 160 × (1 + sizeBonus) 计算注入 CSS 变量，最大 +20%

即最小形态（sizeBonus=0）为 160px / 184px 两档，养大后按加成放大

HomeWhale（首页吉祥物）

固定宽 240px（高约 171px），.yg-hwhale { width: 240px; }，无体型加成

WordBubble

宽 280px，尾泡指向角色 spoutAnchor

角色部件比例（viewBox 210×150 内，所有角色共用此构图基准）

主体轮廓：占画布约 69% × 69%（对应原鲸鱼身体椭圆 cx=95 cy=85 rx=72 ry=52）

核心体块：约 rx=56 ry=26 的"发声腹区"（对应大肚子）

尾/翼等延伸部件：跨至 x≈158→198 区间（对应尾鳍跨度）

"发声出口"（对应水柱）：高约 26 单位，位于 spoutAnchor

新角色必须在此构图内保持同等体量，不得缩成小图标或撑出画布。

3.3 发音反馈通用契约（每套角色必备）
原鲸鱼	通用要求	各主题等价表现（见 §3.4）
腹部 0.6s 脉动	"发声腹区"0.6s 脉动	见下表"脉动部位"
水柱 scaleY 跳动	spoutAnchor 处出口跳动	见下表"出口跳动"
紫 ♪♫ 上浮	♪♫ 上浮，颜色改用主题 accent	统一
点击朗读 / hover 1.03 / active 0.96	完全保留	完全保留
3.4 7 套主题角色推荐（替代蓝色鲸鱼）
原则：轮廓与鲸鱼体量相当（横向宽体、有明确发声口），同尺寸替换；主色避开三色。

主题	角色	视觉描述	idleAnim	speakAnim（脉动部位 + 出口跳动）	clickAnim	spoutAnchor（估）
fish 大鱼海棠	鲲（红白锦鲤/巨鲲）	朱红身 #c0392b + 白肚 + 金鳍 #d4a017，墨线 #7b241c，尾鳍如海棠花瓣	8s 缓慢摆尾 + 轻浮	腹部鳞片 0.6s 脉动；口中气泡串跳动	摆尾加速 + 吐一圈海棠花瓣	口中，约 (40, 80)
moon 秦时明月	机关兽·玄鸟（青铜机关鸟）	青灰铜身 #4a5a6a + 暗金纹 #b8860b，齿轮关节，墨线 #2f3a44	齿轮缓转 + 翅膀微张合	胸腔机关 0.6s 脉动；喙部开合 + 暗金光点跳动	展翅 + 齿轮加速 + 剑气细线	喙部，约 (35, 75)
castle 哈尔的移动城堡	迷你移动城堡（铁皮小屋兽）	铁皮拼贴 #8b7355 + 黄铜烟囱 #c9a227 + 青绿窗，墨线 #5c4a32	烟囱冒蒸汽 + 3.4s 轻晃	烟囱 0.6s 脉动冒烟；屋顶风向标跳动	烟囱喷蒸汽 + 窗户亮灯	烟囱顶，约 (100, 30)
wind 起风了	纸飞机·风之鸢	米白纸身 #f5f0e6 + 翠绿折线 #3cb371 + 晴空蓝描边 #4a90d9	随风轻摆 + 机翼微颤	机身 0.6s 脉动；尾迹气流线跳动	滑翔俯冲 + 拖出气流尾迹	机头，约 (35, 75)
name 你的名字。	结绳·彗星灵	暖橙 #ff8c42 + 深紫 #6a4c93 双色结绳，中心微光核	结绳流动缠绕 + 3.4s 漂浮	光核 0.6s 脉动；彗星尾迹跳动	结绳舒展 + 彗星尾划弧	光核，约 (95, 85)
dream 寻梦环游记	无毛犬但丁（Xolo 灵犬）	深蓝灰身 #3d4a5c + 万寿菊橘项圈 #f28c28 + 发光眼，墨线 #1f2833	摇尾 + 耳朵轻抖	胸口 0.6s 脉动；项圈万寿菊光点跳动	蹦跳 + 撒一圈万寿菊花瓣	嘴部，约 (45, 85)
spider 平行宇宙	Q 版蜘蛛侠	红蓝战衣 #e23636/#2b3a67 + 黑网纹 + 印刷网点质感，粗墨线	蹲伏待机 + 手指微动	胸口蜘蛛徽 0.6s 脉动；手腕蛛丝线跳动	弹跳 + 甩蛛丝 + 网点闪动	手腕，约 (40, 80)
撞色处理：spider 红 #e23636、fish 朱红 #c0392b 与 der 红 #e5484d 相近，须以大面积非红主色（fish 金鳍+白肚、spider 蓝 #2b3a67）平衡并留白。

3.5 角色在各界面的动作分布
界面	组件	原鲸鱼行为	新角色统一行为
首页/功能选择页 hero	HomeWhale → size="home"	240px、3.4s 漂浮、hover 暂停+1.04、点击鼓身 1.08	240px；3.4s 主题 idleAnim；hover 暂停 idle + 1.04；点击 clickAnim + 吐 WordBubble（尾泡指向 spoutAnchor）
学习/测试/复习卡内	WhaleSpeaker → size="speaker"	160/184px、可点朗读、发音反馈、成长形态	同尺寸（含 sizeBonus 注入 CSS 变量）；点击朗读；speakAnim；成长 0~3 阶按主题色深浅/装饰递增表现
听力/听写题面	VoiceQuestion 内 WhaleSpeaker	可反复点听	同左，speakAnim
单词泡泡	WordBubble	尾泡指向鲸鱼水柱	尾泡指向新角色 spoutAnchor
时间胶囊弹窗	CapsuleModal 未拆态	蓝鲸衔金胶囊	换主题角色衔胶囊，呼吸放大；已拆态不变
成长庆祝窗	首页进化弹窗	大鲸 + 海豚音	换主题角色大图 + 海豚音不变
3.6 成长形态映射（0~3 阶）
保留原成长档案 0~3 阶逻辑，每套角色四档差异（示例）：

fish：0 阶红白锦鲤 → 1 阶加金色光环 → 2 阶金鳞鲲 → 3 阶五彩鲲（海棠花瓣环绕）

moon：0 阶青铜玄鸟 → 1 阶金纹光环 → 2 阶暗金机关兽 → 3 阶鎏金玄鸟（剑气环）

其余同理：0 基础色 → 1 加光环 → 2 换高级配色 → 3 加主题特效环

冬季围巾逻辑保留（11~2 月），颜色随主题 accent

4. 验收清单（agent 自检）
□ themeStore 持久化生效，8 主题切换即时全站刷新，默认 whale 与原版完全一致。
□ 7 套 ThemeDecor 背景半透、页面根无实底、pointer-events:none、尊重 reduced-motion。
□ 角色 viewBox="0 0 210 150"；WhaleSpeaker 160px / 窄屏 184px / sizeBonus 注入 CSS 变量；HomeWhale 240px；WordBubble 280px——与原值逐项一致。
□ 主体轮廓约占画布 69%×69%，发声腹区/出口位置与鲸鱼构图对应，未缩水未溢出。
□ 点击朗读、hover 1.03、active 0.96、发音反馈（脉动+出口跳动+音符上浮）全部保留。
□ WordBubble 尾泡指向各角色 spoutAnchor。
□ 三色铁律未被主题色侵占；yg-* 组件类、判分 chip、Timer、tts、voiceSfx 未改动。
□ vue-tsc --noEmit 通过；prefers-reduced-motion 下装饰静止。
□ 设置页有主题选择器，切换播 playNext 小鸭音。
