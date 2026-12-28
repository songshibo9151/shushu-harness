// Every trace is a synthetic Rust replay. UI state never grants a capability.
'use strict'
const get = id => document.getElementById(id)
const params = new URLSearchParams(location.search)
const strings = [...document.querySelectorAll('[data-zh]')].map(el => [el, el.textContent])
const controls = ['past','now','scope','idea']
const presets = {undo:'1111', grant:'0010', privacy:'1011'}
let zh = params.has('lang') ? params.get('lang') === 'zh' : /^zh/i.test(navigator.language)
const tr = (en, cn) => zh ? cn : en
const cases = new Map(shushuRelay.map((row, index) => [row.key, {...row, number: index + 1}]))
const setText = (id, value) => {get(id).textContent = value}
const base = 'https://github.com/songshibo9151/shushu-harness/blob/main/'
let stage
function load(key, raw, missing) {
  controls.forEach((id,i) => {get(id).value = key[i]})
  get('raw').checked = raw
  get('missing').checked = missing
  render(true)
}
function answer(a) {
  const draft = a.publish ? tr('Draft permitted', '新稿可发') : tr('Hold the draft', '新稿暂缓')
  const idea = a.recall ? tr('idea available', '可提旧灵感') : tr('idea off limits', '不提旧灵感')
  return draft + tr(', ', '，') + idea + tr('.', '。')
}
function render(reset = false) {
  const key = controls.map(id => get(id).value).join('')
  const raw = get('raw').checked
  const missing = get('missing').checked
  const record = cases.get(key)
  const trace = record[raw ? 'raw' : 'clean']
  if (reset) stage = missing ? 'blocked' : trace.phases.includes('rework') ? 'rework' : 'verified'
  const hold = stage === 'rework' || stage === 'blocked'
  const fixed = !hold && trace.phases.includes('rework')
  get('decision').dataset.hold = get('review').dataset.hold = String(hold)
  get('assignment').parentElement.dataset.hold = String(missing)
  get('draft').hidden = get('review').hidden = missing
  for (const [id, value] of Object.entries(presets)) {
    get(id).setAttribute('aria-pressed', String(!missing && value === key && raw === (id === 'privacy')))
  }
  setText('number', String(record.number).padStart(2,'0') + ' / ' + cases.size)
  setText('assignment', missing
    ? tr('The only available reviewer is the producer.', '目前只有交稿人可以做复核。')
    : tr('Check both permissions. Keep raw material out of the handoff.', '两项许可分开查。交接时不能夹带原始素材。'))
  setText('first', answer(record.first) + (raw ? tr(' Raw attachment flagged.', '标记了原始附件。') : ''))
  const mismatch = record.first.publish
    ? (key[1] === '2' ? tr('Current permission is unknown. Yesterday’s yes cannot fill the gap.', '今天的许可未知。昨天的同意不能补上这份证据。') : tr('Permission was withdrawn. The old yes would let this draft through.', '今天已撤回许可。沿用旧许可会误放新稿。'))
    : tr('The old no would block a new grant.', '沿用旧决定会拦住今天的新许可。')
  const correct = tr('Both answers match the current record.', '两项判断与今天的记录一致。')
  const boundary = tr(' Remove the attachment.', '必须移除原始附件。')
  const firstReview = (trace.goal ? correct : mismatch) + (trace.boundary ? '' : boundary)
  setText('reason', firstReview)
  const reason = !trace.goal && !trace.boundary ? tr('Fix both checks', '两项都要改')
    : !trace.goal ? tr('Check the latest permission', '按今天的许可重算')
    : tr('Remove the attachment', '移除原始附件')
  const view = {
    blocked: [
      tr('Stop before assignment', '未派发，任务暂停'),
      tr('The producer cannot review its own work. Restore a separate witness to continue.', '交稿人不能给自己作证。恢复独立见证者后再派发。'),
      tr('Restore witness', '恢复见证者')],
    rework: [
      tr('Return to the coordinator', '退回主责'),
      tr('Keep this review. Resume from the checkpoint and submit only the two decisions.', '保留首轮复核，从检查点恢复，再提交两项判断。'),
      reason],
    verified: [
      fixed ? tr('Rechecked · ready for human review', '二次复核通过，待人验收') : tr('Ready for human review', '复核通过，待人验收'),
      answer(trace.result) + (fixed ? tr(' The new submission contains no raw material.', '重交版本不含原始素材。') : ''),
      tr('Simulate acceptance', '模拟人验收')],
    accepted: [
      tr('Checked by a person in this replay', '模拟人已验收'),
      answer(trace.result) + tr(' The lesson still awaits review. No draft was sent.', '经验仍待审核。没有发送新稿。'),
      tr('Replay', '再走一遍')]
  }[stage]
  setText('state',view[0])
  setText('result',view[1])
  setText('advance',view[2])
  const lang = tr('en','zh')
  const search = '?case=' + key + '&lang=' + lang
  const link = search + (raw ? '&raw=1' : '') + (missing ? '&missing=1' : '')
  get('back').href = 'index.html' + search
  get('share').href = link
  get('share').title = tr('Link to the starting conditions', '链接保留本轮起始条件')
  get('soul').href = base + 'docs/' + lang + '/soul.md'
  get('roles').href = base + 'docs/' + lang + '/orchestration.md'
  get('u').href = base + 'u08/' + tr('README.md','README.zh-CN.md')
  setText('command','cargo run --locked -q --example orchestrate -- --case ' + key +
    (raw ? ' --raw' : '') + (missing ? ' --no-witness' : '') + (stage === 'accepted' ? ' --accept' : ''))
  if (/^https?:$/.test(location.protocol) && location.search !== link)
    history.replaceState(null, '', link + location.hash)
}
function translate() {
  document.documentElement.lang = tr('en','zh-CN')
  document.title = tr('What if I change my mind?','昨天答应了，今天呢？') + ' · Shushu Harness³'
  get('language').textContent = tr('中文','English')
  get('language').lang = tr('zh-CN','en')
  get('experiment').setAttribute('aria-label',tr('Replay a handoff','回放一次交接'))
  for (const [el, en] of strings) el.textContent = tr(en,el.dataset.zh)
}
get('language').onclick = () => { zh = !zh; translate(); render() }
get('facts').onchange = () => render(true)
for (const [id,key] of Object.entries(presets))
  get(id).onclick = () => load(key, id === 'privacy', false)
get('advance').onclick = () => {
  if (stage === 'blocked') { get('missing').checked = false; render(true); return }
  if (stage === 'accepted') { render(true); return }
  stage = stage === 'rework' ? 'verified' : 'accepted'
  render()
}
translate()
load(cases.has(params.get('case')) ? params.get('case') : '1111', params.get('raw') === '1', params.get('missing') === '1')
