const byId = id => document.getElementById(id)
const choices = [...document.querySelectorAll('.choices button')]
const hints = [
  ['One test passed. Detach before the next assertion.', 'Reconnect to check the coupon edge case.', 'Both tests passed in the same terminal.'],
  ['Leave while the scripted reviewer checks a slug.', 'Reconnect to see the result of the review.', 'The reviewer checked repeated spaces in the same job.'],
  ['Detach before SQLite builds the index.', 'Reconnect to inspect the row count.', 'The index was created and the original row survived.'],
]
let selected = 0
let step = 0
function render() {
  const demo = window.demos[selected]
  choices.forEach((button, i) => button.setAttribute('aria-pressed', i === selected))
  byId('filename').textContent = byId('path').textContent = demo.name + '.py'
  byId('source').replaceChildren(...demo.code.map(row => {
    const line = document.createElement('div')
    for (const [color, text] of row) {
      const span = document.createElement('span')
      span.style.color = color
      span.textContent = text
      line.append(span)
    }
    return line
  }))
  byId('command').textContent = 'python3 -u ' + demo.name + '.py'
  byId('output').textContent = step === 2 ? demo.after : demo.before
  byId('away').hidden = step !== 1
  byId('connection').textContent = ['Attached', 'Detached', 'Reattached'][step]
  byId('hint').textContent = hints[selected][step]
  byId('step').textContent = ['Detach', 'Reconnect', 'Replay'][step]
}
choices.forEach((button, i) => button.onclick = () => {
  selected = i
  step = 0
  render()
})
byId('step').onclick = () => {
  step = (step + 1) % 3
  render()
}
byId('copy').onclick = async event => {
  const button = event.currentTarget
  try {
    await navigator.clipboard.writeText(byId('commands').textContent)
    button.textContent = 'Copied'
  } catch {
    window.getSelection().selectAllChildren(byId('commands'))
    button.textContent = 'Text selected'
  }
  setTimeout(() => { button.textContent = 'Copy' }, 2000)
}
if (window.demos) render()
else byId('demo').hidden = true
