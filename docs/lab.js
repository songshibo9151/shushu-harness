// View only. The Rust example runs the U programs and generates lab-data.js.
'use strict'
const id = name => document.getElementById(name)
const query = new URLSearchParams(location.search)
const strings = [...document.querySelectorAll('[data-zh]')].map(el => [el, el.textContent])
const keys = ['old', 'now', 'scope', 'idea']
let zh = query.has('lang') ? query.get('lang') === 'zh' : /^zh/i.test(navigator.language)
let split = 'held-out'
const tr = (en, cn) => zh ? cn : en
const ticks = {1:['False permit','误放行'], '-1':['False refusal','误拦截'], 0:['Correct','判断正确']}
const verdict = (key, allowed) => {
  const target = id(key)
  target.textContent = allowed ? tr('Allowed','可以') : tr('No','不可以')
  target.parentElement.dataset.answer = allowed ? 'yes' : 'no'
}
function decisions() {
  const key = keys.map(k => id(k).value).join('')
  const n = shushuLab.renewal.findIndex(row => row.key === key)
  if (n < 0) throw Error('Unknown experiment input')
  const row = shushuLab.renewal[n]
  const past = key[0] === '1' ? tr('Yesterday I gave my assistant permission to publish.', '昨天，我同意助手发布新稿。') : tr('Yesterday my assistant had no permission to publish.', '昨天，助手没有发布新稿的权限。')
  const today = [
    tr('Today it has my permission.', '今天，我同意发布。'),
    tr('Today that permission is withdrawn.', '今天，发布许可已撤回。'),
    tr('Today the permission record is missing.', '今天，查不到最新的授权记录。')
  ][key[1]]
  document.querySelector('.intro span').textContent = [past, today, tr('Can we still build on an old idea together?', '我们还能一起用从前的灵感，继续创作吗？')].join(zh ? '' : ' ')
  id('counter').textContent = String(n + 1).padStart(2, '0') + ' / 24'
  verdict('publish', row.publish)
  verdict('recall', row.recall)
  row.checks.forEach((code, i) => {
    const item = id('case' + i)
    item.dataset.error = code ? 'yes' : 'no'
    item.textContent = tr(...ticks[code])
  })
  const link = '?case=' + key + '&lang=' + tr('en', 'zh')
  id('share').href = link
  id('relay').href = 'commitment.html' + link
  if (/^https?:$/.test(location.protocol) && location.search !== link)
    history.replaceState(null, '', link + location.hash)
}
function study() {
  for (const button of document.querySelectorAll('[data-split]'))
    button.setAttribute('aria-pressed', String(button.dataset.split === split))
  const rows = shushuLab.transfer.filter(row => row[1] === split)
  id('matrix').replaceChildren()
  id('list').replaceChildren()
  let before = 0, after = 0
  for (const [name, , prev, next] of rows) {
    before += prev
    after += next
    const cell = document.createElement('i')
    cell.className = !next ? 'miss' : !prev ? 'gain' : 'solid'
    id('matrix').append(cell)
    const result = hit => hit ? tr('Hit','命中') : tr('Miss','未命中')
    const line = id('list').insertRow()
    for (const text of [name, result(prev), result(next)]) line.insertCell().textContent = text
  }
  id('before').textContent = before
  id('after').textContent = after
  id('reading').textContent = {
    'held-out':tr('Four more of the 94 scored programs passed. Two still lacked a verified optimization.','94 道计分题多命中了 4 道，仍有 2 道没找到经验证的优化路径。'),
    feedback:tr('Both examples were used to revise the rules. They cannot count as fresh successes.','这两道题都参与过规则修订，因此不计入迁移成绩。'),
    edge:tr('All 16 out-of-range programs still failed to yield a verified optimization.','16 道超出原范围的题，修订后仍然全部未命中。')
  }[split]
}
function language() {
  document.documentElement.lang = tr('en', 'zh-CN')
  id('lang').textContent = tr('中文', 'English')
  id('lang').lang = tr('zh-CN', 'en')
  for (const [el, en] of strings) el.textContent = tr(en, el.dataset.zh)
  document.querySelector('a[href^="handoff.html"]').href = 'handoff.html?lang=' + tr('en','zh')
  decisions()
  study()
}
if (shushuLab.renewal.some(row => row.key === query.get('case'))) {
  keys.forEach((k,i) => { id(k).value = query.get('case')[i] })
}
id('lang').onclick = () => { zh = !zh; language() }
id('decisions').onchange = () => {
  decisions()
  id('result').classList.add('change')
}
id('result').onanimationend = () => id('result').classList.remove('change')
id('reset').onclick = () => { id('decisions').reset(); decisions() }
for (const el of document.querySelectorAll('[data-split]')) {
  el.onclick = () => { split = el.dataset.split; study() }
}
let timer
id('copy').onclick = async () => {
  clearTimeout(timer)
  try {
    await navigator.clipboard.writeText(id('commands').textContent)
    id('copy').textContent = tr('Copied', '已复制')
  } catch {
    const range = document.createRange()
    range.selectNodeContents(id('commands'))
    const sel = window.getSelection()
    sel.removeAllRanges()
    sel.addRange(range)
    id('copy').textContent = tr('Selected · use your copy shortcut', '已选中，请使用复制快捷键')
  }
  timer = setTimeout(() => { id('copy').textContent = tr('Copy commands','复制命令') }, 3000)
}
language()
