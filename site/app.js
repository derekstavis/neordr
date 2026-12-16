const byId = (id) => document.getElementById(id)
const panes = {
  checkout: 'Tests',
  review: 'Agent review',
  migrate: 'Migration',
}
const tour = [
  ['review', 'chat', 'On your phone, check the agent’s reply in Moshi Chat.', 'Show editor'],
  ['review', 'term', 'Term opens the same agent pane alongside checkout.py.', 'Check tests'],
  ['checkout', 'term', 'Switch panes in storefront to check the coupon tests.', 'See results'],
  [
    'checkout',
    'term',
    'Both tests passed. Now open a different Neovim workspace.',
    'Open accounts',
  ],
  [
    'migrate',
    'term',
    'Accounts runs in another editor. Check the SQLite migration.',
    'See results',
  ],
  ['migrate', 'term', 'The row survived. Your storefront editor is still open.', 'Back to chat'],
]
let index = 0
let timer
function stopPlayback() {
  clearTimeout(timer)
  byId('pause').hidden = true
}
function select(next) {
  stopPlayback()
  index = next
  render()
}
function play() {
  select(0)
  byId('pause').hidden = false
  function advance() {
    index++
    render()
    if (index === tour.length - 1) stopPlayback()
    else timer = setTimeout(advance, 3200)
  }
  timer = setTimeout(advance, 3400)
}
byId('play').onclick = play
byId('pause').onclick = () => {
  stopPlayback()
  byId('step').focus()
}
function sidebar() {
  const groups = new Map()
  for (const { workspace, name } of window.demos) {
    if (!groups.has(workspace)) {
      const group = document.createElement('div')
      const label = document.createElement('h3')
      label.textContent = workspace
      group.append(label)
      groups.set(workspace, group)
      byId('workspaces').append(group)
    }
    const button = document.createElement('button')
    button.textContent = panes[name]
    button.dataset.pane = name
    button.onclick = () => select(tour.findIndex(([pane]) => pane === name))
    groups.get(workspace).append(button)
  }
}
function render() {
  const [name, mode, hint, action] = tour[index]
  const demo = window.demos.find((item) => item.name === name)
  const chat = mode === 'chat'
  for (const button of document.querySelectorAll('[data-pane]')) {
    button.setAttribute('aria-pressed', button.dataset.pane === name)
  }
  byId('chatMode').disabled = name !== 'review'
  byId('chatMode').setAttribute('aria-pressed', chat)
  byId('termMode').setAttribute('aria-pressed', !chat)
  byId('chat').hidden = !chat
  byId('term').hidden = chat
  byId('filename').textContent = byId('path').textContent = demo.filename
  if (name === 'review') {
    byId('question').textContent = demo.before.split('› ')[1]
    byId('reply').textContent = demo.after.split('Agent › ')[1]
  }
  byId('source').replaceChildren(
    ...demo.code.map((row) => {
      const line = document.createElement('div')
      for (const [color, text] of row) {
        const span = document.createElement('span')
        span.style.color = color
        span.textContent = text
        line.append(span)
      }
      return line
    }),
  )
  byId('command').textContent = 'python3 -u ' + demo.name + '.py'
  const finished = name === 'review' || name === tour[index - 1]?.[0]
  byId('output').textContent = finished ? demo.after : demo.before
  byId('hint').textContent = hint
  byId('step').textContent = action
}
byId('step').onclick = () => select((index + 1) % tour.length)
byId('chatMode').onclick = () => select(0)
byId('termMode').onclick = () => {
  if (index === 0) select(1)
}
byId('inspect').onclick = () => {
  select(1)
  byId('termMode').focus()
}
byId('copy').onclick = async (event) => {
  const button = event.currentTarget
  try {
    await navigator.clipboard.writeText(byId('commands').textContent)
    button.textContent = 'Copied'
  } catch {
    window.getSelection().selectAllChildren(byId('commands'))
    button.textContent = 'Text selected'
  }
  setTimeout(() => {
    button.textContent = 'Copy'
  }, 2000)
}
if (window.demos) {
  sidebar()
  render()
} else {
  byId('demo').hidden = true
  byId('play').hidden = true
}
