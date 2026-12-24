// SPDX-License-Identifier: GPL-2.0-or-later
// All words of the page: English, Simplified Chinese, Japanese.

export const LANGUAGES = ['en', 'zh', 'ja'];

const T = {
  games: ['Games', '游戏', 'ゲーム'],
  settings: ['Settings', '设置', '設定'],
  add_game: ['Add a game', '添加游戏', 'ゲームを追加'],
  back: ['Back', '返回', '戻る'],
  close: ['Close', '关闭', '閉じる'],
  cancel: ['Cancel', '取消', 'キャンセル'],
  try_again: ['Try again', '重试', 'もう一度'],

  empty_library: [
    'NScript plays old Japanese visual novels made with NScripter or ONScripter that you bring.',
    'NScript 可以运行你自备的 NScripter 或 ONScripter 视觉小说。',
    'NScript は、お手持ちの NScripter・ONScripter 製ノベルゲームを遊ぶためのアプリです。'],
  stays_here: [
    'Games stay in this browser. They are never uploaded.',
    '游戏只保存在此浏览器中，绝不会上传。',
    'ゲームはこのブラウザの中にだけ保存され、アップロードされることはありません。'],
  continue_game: ['Continue', '继续', '続きから'],
  about_game: ['About {0}', '关于{0}', '{0}について'],
  stopped_at: ['Stopped at {0}', '上次停在 {0}', '{0} に中断'],
  stopped_yesterday: ['Stopped yesterday', '昨天玩过', '昨日中断'],
  stopped_on: ['Stopped on {0}', '上次停在 {0}', '{0} に中断'],
  today: ['Today', '今天', '今日'],
  yesterday: ['Yesterday', '昨天', '昨日'],
  not_started: ['Not started', '尚未开始', '未プレイ'],
  script_error: ['Cannot read the script', '无法读取脚本', 'スクリプトを読めません'],
  today_at: ['Today, {0}', '今天 {0}', '今日 {0}'],
  yesterday_at: ['Yesterday, {0}', '昨天 {0}', '昨日 {0}'],
  date_at: ['{0}, {1}', '{0} {1}', '{0} {1}'],
  copying_name: ['Copying {0}', '正在复制 {0}', '{0} をコピー中'],
  added_name: ['{0} was added', '已添加 {0}', '{0} を追加しました'],
  adding_failed: ['Adding {0} did not work', '添加 {0} 失败', '{0} を追加できませんでした'],

  start_at_title: ['Start at the title screen', '从标题画面开始', 'タイトル画面から始める'],
  start: ['Start', '开始', 'はじめる'],
  saves: ['Saves', '存档', 'セーブデータ'],
  game_settings: ['Settings for this game', '此游戏的设置', 'このゲームの設定'],
  files: ['Files', '文件', 'ファイル'],
  remove_game: ['Remove game', '移除游戏', 'ゲームを削除'],
  remove_title: ['Remove {0}?', '移除 {0}？', '{0} を削除しますか？'],
  remove_text: [
    'The game and its saves are deleted from this browser.',
    '游戏及其存档将从此浏览器中删除。',
    'ゲームとセーブデータがこのブラウザから削除されます。'],
  remove: ['Remove', '移除', '削除'],

  choose_folder: ['Choose a folder', '选择文件夹', 'フォルダを選ぶ'],
  choose_folder_text: ['A game folder on this device', '此设备上的游戏文件夹', 'この端末にあるゲームのフォルダ'],
  open_archive: ['Open an archive', '打开压缩包', '圧縮ファイルを開く'],
  open_archive_text: ['zip, 7z or rar', 'zip、7z 或 rar', 'zip、7z、rar'],
  drop_hint: [
    'You can also drop a game folder or archive on this page.',
    '也可以把游戏文件夹或压缩包拖到此页面。',
    'ゲームのフォルダや圧縮ファイルをこのページにドロップすることもできます。'],
  drop_now: ['Drop to add the game', '松开即可添加游戏', 'ドロップするとゲームを追加します'],
  copied_into_app: ['The game is copied into this browser.', '游戏会复制到此浏览器中。', 'ゲームはこのブラウザの中にコピーされます。'],

  preparing: ['Preparing', '正在准备', '準備中'],
  copying_note: ['You can leave this screen, the copy goes on.', '可以离开此画面，复制会继续进行。', 'この画面を離れてもコピーは続きます。'],
  keep_open: ['Keep this page open until the copy is done.', '复制完成前请不要关闭此页面。', 'コピーが終わるまでこのページを閉じないでください。'],
  progress_of: ['{0} of {1}', '{0} / {1}', '{0} / {1}'],
  copied_label: ['Copied', '已复制', 'コピー済み'],
  copy_footnote: [
    'You can delete the original afterwards. Clearing this browser’s data also removes the games, so save your saves to a file now and then.',
    '复制完成后可以删除原文件。清除浏览器数据也会删除游戏，请不时把存档保存为文件。',
    'コピーが終われば元のファイルは削除できます。ブラウザのデータを消去するとゲームも消えるため、ときどきセーブデータをファイルに保存してください。'],
  stop_copying: ['Stop copying', '停止复制', 'コピーを中止'],
  no_space: ['There is not enough free space. The game needs {0}.', '可用空间不足。此游戏需要 {0}。', '空き容量が足りません。このゲームには {0} 必要です。'],
  cannot_read: ['The file cannot be read.', '无法读取此文件。', 'ファイルを読めません。'],
  one_at_a_time: ['Another game is being copied.', '正在复制另一个游戏。', '別のゲームをコピー中です。'],

  can_be_played: ['This game can be played.', '可以运行此游戏。', 'このゲームは遊べます。'],
  check_script: ['Script', '脚本', 'スクリプト'],
  check_picture: ['Picture', '画面', '画面'],
  check_size: ['Size', '大小', 'サイズ'],
  check_archives: ['Pictures and sound', '图像和声音', '画像と音声'],
  archives_one: ['{0} archive', '{0} 个封包', 'アーカイブ {0} 個'],
  archives: ['{0} archives', '{0} 个封包', 'アーカイブ {0} 個'],
  loose_files: ['Loose files', '零散文件', '個別のファイル'],
  check_saves: ['Saves in the folder', '文件夹中的存档', 'フォルダ内のセーブデータ'],
  saves_kept: ['They are kept, and you can load them.', '存档会保留，可以读取。', 'そのまま残り、ロードできます。'],
  check_font: ['Font', '字体', 'フォント'],
  font_included: ['Included', '自带', '付属'],
  font_not_included: ['Not included', '未自带', 'なし'],
  font_note: ['The app uses its own font.', '将使用本应用的字体。', 'アプリのフォントを使います。'],
  picture_size: ['{0} × {1}', '{0} × {1}', '{0} × {1}'],
  play: ['Play', '开始游戏', 'プレイ'],
  later: ['Later', '以后再说', 'あとで'],

  loading: ['Loading', '正在载入', '読み込み中'],
  saving_place: ['Saving your place', '正在保存进度', '中断位置を保存中'],
  log: ['Log', '日志', 'ログ'],
  back_to_games: ['Back to games', '返回游戏列表', 'ゲーム一覧へ戻る'],
  log_empty: ['The log is empty.', '日志为空。', 'ログはありません。'],
  control_games: ['Games', '游戏', 'ゲーム'],
  control_menu: ['Game menu', '游戏菜单', 'メニュー'],
  control_auto: ['Auto', '自动', 'オート'],
  control_skip: ['Skip', '快进', 'スキップ'],
  control_older: ['Older text', '回看', '履歴'],
  control_hide: ['Hide text', '隐藏文字', '文字を消す'],
  show_controls: ['Show buttons', '显示按钮', 'ボタンを表示'],
  disk_full: [
    'There is not enough free space in the browser for this game.',
    '浏览器的可用空间不足，放不下此游戏。',
    'ブラウザの空き容量が足りないため、このゲームを保存できません。'],
  engine_stopped: ['The engine stopped: {0}', '引擎已停止：{0}', 'エンジンが停止しました：{0}'],
  full_screen: ['Full screen', '全屏', '全画面'],
  leave_full_screen: ['Leave full screen', '退出全屏', '全画面を終了'],
  next_text: ['Next text', '下一句', '次の文章'],
  game_picture: ['Game picture', '游戏画面', 'ゲーム画面'],
  older_empty: ['There is no older text yet.', '还没有可回看的文字。', 'まだ履歴はありません。'],
  paused: ['Paused', '已暂停', '一時停止中'],

  last_place: ['Last place', '上次的位置', '前回の場所'],
  slot: ['Slot {0}', '存档 {0}', 'スロット {0}'],
  delete_slot: ['Delete slot {0}', '删除存档 {0}', 'スロット {0} を削除'],
  delete_slot_title: ['Delete slot {0}?', '删除存档 {0}？', 'スロット {0} を削除しますか？'],
  delete_slot_text: ['This save cannot be brought back.', '删除后无法恢复。', '削除したデータは元に戻せません。'],
  delete: ['Delete', '删除', '削除'],
  save_to_file: ['Save to a file', '保存为文件', 'ファイルに保存'],
  bring_saves: ['Bring in saves', '导入存档', 'セーブデータを取り込む'],
  saves_format: [
    'Saves have the format of NScripter and ONScripter, so you can go on with the same game on a computer.',
    '存档采用 NScripter 和 ONScripter 的格式，可以在电脑上接着玩同一游戏。',
    'セーブデータは NScripter・ONScripter と同じ形式なので、パソコンで同じゲームの続きを遊べます。'],
  no_saves: ['There are no saves yet.', '还没有存档。', 'セーブデータはまだありません。'],
  saves_came_one: ['{0} save file came in.', '已导入 {0} 个存档文件。', 'セーブファイルを {0} 個取り込みました。'],
  saves_came: ['{0} save files came in.', '已导入 {0} 个存档文件。', 'セーブファイルを {0} 個取り込みました。'],

  language: ['Language', '语言', '言語'],
  language_auto: ['Automatic', '自动', '自動'],
  settings_for: ['Settings for {0}', '{0} 的设置', '{0} の設定'],
  section_text: ['Text', '文字', '文章'],
  show_text: ['Show text under the picture when upright', '竖屏时在画面下方显示文字', '縦向きのとき画面の下に文章を表示'],
  text_size: ['Size of the text under the picture', '画面下方文字的大小', '画面の下の文章の大きさ'],
  section_picture: ['Picture', '画面', '画面'],
  smooth: ['Smooth', '平滑', 'なめらか'],
  sharp: ['Sharp pixels', '清晰像素', 'くっきり'],
  section_skip: ['Skip', '快进', 'スキップ'],
  skip_game: ['As the game says', '按游戏设定', 'ゲームの設定どおり'],
  skip_all: ['Also new text', '包括未读', '未読も'],
  skip_read: ['Only text I have read', '仅已读', '既読のみ'],
  section_side: ['Buttons beside the picture', '画面旁的按钮', '画面横のボタン'],
  side_both: ['Both sides', '两侧', '両側'],
  side_left: ['Left', '左侧', '左'],
  side_right: ['Right', '右侧', '右'],
  section_wrong: ['If something looks wrong', '如果显示不正常', '表示がおかしいとき'],
  encoding: ['Text encoding', '文字编码', '文字コード'],
  encoding_automatic: ['Automatic', '自动', '自動'],
  encoding_automatic_found: ['Automatic ({0})', '自动（{0}）', '自動（{0}）'],
  section_help: ['Help', '帮助', 'ヘルプ'],
  touch_help: ['Help with touches', '触摸操作说明', 'タッチ操作の説明'],

  storage: ['Storage', '存储空间', '保存容量'],
  storage_used: ['Used', '已使用', '使用中'],
  storage_of: ['{0} of {1}', '{0} / {1}', '{0} / {1}'],
  unknown: ['Unknown', '未知', '不明'],
  storage_kept: ['The browser will not delete the games by itself.', '浏览器不会自行删除游戏。', 'ブラウザがゲームを勝手に削除することはありません。'],
  storage_may_go: [
    'The browser may delete the games when space is low. Save your saves to a file now and then.',
    '空间不足时，浏览器可能会删除游戏。请不时把存档保存为文件。',
    '空き容量が少なくなると、ブラウザがゲームを削除することがあります。ときどきセーブデータをファイルに保存してください。'],

  ios_title: ['Add NScript to your Home Screen', '请将 NScript 添加到主屏幕', 'NScript をホーム画面に追加してください'],
  ios_delete: [
    'Safari deletes the data of web pages that were not opened for 7 days, unless the page is on the Home Screen. Tap Share, then “Add to Home Screen”.',
    '如果网页 7 天没有打开，Safari 会删除它的数据，添加到主屏幕的网页除外。请点“共享”，再点“添加到主屏幕”。',
    'Safari は、7 日間開かなかったウェブページのデータを削除します。ホーム画面に追加したページは削除されません。「共有」から「ホーム画面に追加」を選んでください。'],
  ios_before: [
    'Do this before you add games: the Home Screen version keeps its own games, apart from Safari.',
    '请在添加游戏之前完成：主屏幕版本与 Safari 分开保存游戏。',
    'ゲームを追加する前に行ってください。ホーム画面版のゲームは、Safari とは別に保存されます。'],

  section_about: ['About', '关于', 'このアプリについて'],
  version: ['Version', '版本', 'バージョン'],
  license: ['License', '许可证', 'ライセンス'],
  source: ['Source code', '源代码', 'ソースコード'],
  about_fonts: [
    'Fonts: BIZ UDGothic and Noto Sans SC under the SIL Open Font License 1.1. Instruments: TimGM6mb under GPL-2.',
    '字体：BIZ UDGothic 和 Noto Sans SC，SIL Open Font License 1.1。音色库：TimGM6mb，GPL-2。',
    'フォント：BIZ UDGothic、Noto Sans SC（SIL Open Font License 1.1）。音源：TimGM6mb（GPL-2）。'],
  font_licences: ['Font licences', '字体许可证', 'フォントのライセンス'],

  help_title: ['How to play by touch', '触摸操作方法', 'タッチ操作'],
  help_first: ['Shown before the first game.', '首次开始游戏前会显示此说明。', '最初のゲームを始める前に表示されます。'],
  help_tap: ['Tap', '轻点', 'タップ'],
  help_tap_text: ['Next text.', '显示下一句。', '次の文章へ進みます。'],
  help_hold: ['Hold', '按住', '長押し'],
  help_hold_text: ['Skips until you lift your finger.', '快进，松开手指即停止。', '指を離すまでスキップします。'],
  help_two: ['Tap with two fingers', '双指轻点', '2 本指でタップ'],
  help_two_text: ['Opens the menu of the game, like a right click.', '打开游戏菜单，相当于鼠标右键。', '右クリックと同じく、ゲームのメニューを開きます。'],
  help_swipe: ['Swipe down', '向下滑动', '下にスワイプ'],
  help_swipe_text: ['Shows older text.', '回看之前的文字。', '前の文章を表示します。'],
  help_choice: ['Slide to a choice', '滑动到选项', '選択肢まで指を滑らせる'],
  help_choice_text: [
    'The choice under your finger lights up. Lift to choose it. A tap just beside a small button also counts.',
    '手指所在的选项会亮起，松开即可选择。点在小按钮旁边也有效。',
    '指の下の選択肢が光り、離すと決定します。小さなボタンは少し外れて押しても反応します。'],
  start_playing: ['Start playing', '开始游戏', 'ゲームを始める'],

  start_elsewhere: [
    'NScript is open in another tab. Close it there, then try again.',
    'NScript 已在另一个标签页中打开。请先关闭那一页，再重试。',
    'NScript は別のタブで開いています。そのタブを閉じてから、もう一度お試しください。'],
  start_unsupported: [
    'This browser cannot run NScript. Update it, or use a newer Safari, Chrome, Edge or Firefox.',
    '此浏览器无法运行 NScript。请更新浏览器，或使用新版的 Safari、Chrome、Edge 或 Firefox。',
    'このブラウザでは NScript を使えません。ブラウザを更新するか、新しい Safari、Chrome、Edge、Firefox をお使いください。'],
  start_private: [
    'NScript cannot keep games here. If this is a private window, open a normal one.',
    'NScript 无法在此保存游戏。如果当前是无痕窗口，请改用普通窗口。',
    'ここではゲームを保存できません。プライベートウィンドウの場合は、通常のウィンドウで開いてください。'],
  start_failed: ['NScript did not start.', 'NScript 启动失败。', 'NScript を起動できませんでした。'],
};

let language = 'en';
let locale = 'en';

/** The first of the browser's languages that we have. */
export function preferred(list) {
  for (const tag of list || []) {
    const base = String(tag).toLowerCase().split('-')[0];
    if (LANGUAGES.includes(base)) return base;
  }
  return 'en';
}

export function setLanguage(chosen) {
  const list = navigator.languages || [navigator.language];
  language = LANGUAGES.includes(chosen) ? chosen : preferred(list);
  // Dates follow the region of the browser if it has one for this language.
  locale = list.find((tag) => String(tag).toLowerCase().startsWith(language))
    || { en: 'en', zh: 'zh-CN', ja: 'ja-JP' }[language];
  document.documentElement.lang = language === 'zh' ? 'zh-Hans' : language;
  return language;
}

export function t(key, ...values) {
  const text = T[key] ? T[key][LANGUAGES.indexOf(language)] : key;
  return text.replace(/\{(\d)\}/g, (_, i) => String(values[Number(i)]));
}

export function plural(key, count) {
  return t(count === 1 ? `${key}_one` : key, count);
}

export function size(bytes) {
  const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'];
  let value = bytes || 0;
  let unit = 0;
  while (value >= 900 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return new Intl.NumberFormat(locale, {
    style: 'unit', unit: units[unit], unitDisplay: 'short',
    maximumFractionDigits: value < 10 && unit > 1 ? 1 : 0,
  }).format(value);
}

export function percent(part) {
  return new Intl.NumberFormat(locale, { style: 'percent' }).format(Math.floor(part * 100) / 100);
}

function daysAgo(millis) {
  const start = (date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  return Math.round((start(new Date()) - start(new Date(millis))) / 86400000);
}

const time = (millis) => new Intl.DateTimeFormat(locale, { hour: 'numeric', minute: '2-digit' }).format(millis);

function date(millis) {
  const other = new Date(millis).getFullYear() !== new Date().getFullYear();
  return new Intl.DateTimeFormat(locale, {
    day: 'numeric', month: 'short', year: other ? 'numeric' : undefined,
  }).format(millis);
}

export function lastPlayed(millis) {
  if (millis == null) return t('not_started');
  const days = daysAgo(millis);
  return days === 0 ? t('today') : days === 1 ? t('yesterday') : date(millis);
}

export function stoppedAt(millis) {
  const days = daysAgo(millis);
  if (days === 0) return t('stopped_at', time(millis));
  return days === 1 ? t('stopped_yesterday') : t('stopped_on', date(millis));
}

export function savedAt(millis) {
  const days = daysAgo(millis);
  if (days === 0) return t('today_at', time(millis));
  return days === 1 ? t('yesterday_at', time(millis)) : t('date_at', date(millis), time(millis));
}
