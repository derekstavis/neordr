// A fixed seed keeps the ridgelines stable when the viewport changes.
function landscape() {
  const canvas = document.getElementById('sky')
  const w = (canvas.width = Math.round(canvas.clientWidth / 2.6))
  const h = (canvas.height = 310)
  const ctx = canvas.getContext('2d')
  let seed = 427
  function random() {
    seed = (seed * 16807) % 2147483647
    return seed / 2147483647
  }
  function rect(x, y, width, height, color) {
    ctx.fillStyle = color
    ctx.fillRect(Math.floor(x), Math.floor(y), Math.ceil(width), Math.ceil(height))
  }
  const sky = ctx.createLinearGradient(0, 0, 0, 240)
  for (const [stop, color] of [
    [0, '#080f1b'],
    [0.35, '#10243d'],
    [0.57, '#194569'],
    [0.78, '#538fa3'],
    [1, '#9ef6cf'],
  ]) {
    sky.addColorStop(stop, color)
  }
  rect(0, 0, w, h, sky)
  for (let i = 0; i < w * 0.63; i++) {
    const x = random() * w,
      y = random() * 175
    if (y < 32 || (Math.abs(x / w - 0.5) < 0.27 && y > 36)) continue
    rect(x, y, 1, 1, 'rgba(201,244,255,' + random() * 0.85 + ')')
    if (random() < 0.06) {
      rect(x - 1, y, 3, 1, '#88bedc98')
      rect(x, y - 1, 1, 3, '#88bedc98')
      rect(x, y, 1, 1, '#fff')
    }
  }
  const moon = Math.round((w < 330 ? 0.89 : 0.81) * w)
  const altitude = w < 330 ? 40 : 69
  const glow = ctx.createRadialGradient(moon, altitude, 4, moon, altitude, 46)
  glow.addColorStop(0, '#8edddf40')
  glow.addColorStop(1, '#8edddf00')
  rect(moon - 46, altitude - 46, 92, 92, glow)
  for (let i = -10; i <= 10; i++)
    for (let j = -10; j <= 10; j++) {
      if (i * i + j * j <= 100 && (i - 4) ** 2 + (j + 4) ** 2 > 80)
        rect(moon + i, altitude + j, 1, 1, '#c2fbe9')
    }
  for (let i = 0; i < 28; i++) {
    const x = random() * w,
      y = 97 + random() * 90
    if (Math.abs(x / w - 0.5) < 0.3) continue
    for (let n = 0; n < 10; n++)
      rect(x + random() * 38 - 19, y + random() * 4, random() * 20, 1, '#86bedd13')
  }
  function pine(x, y, size, color) {
    rect(x, y - size, 1, size, color)
    for (let j = 2; j < size * 0.92; j++) {
      const spread = Math.floor(j * (0.09 + (0.085 * (j % 5)) / 5 + random() * 0.055))
      rect(x - spread, y - size + j, spread * 2 + 1, 1, color)
    }
  }
  const ranges = [
    ['#386486', '#487e99', 129, 52],
    ['#214966', '#2b5878', 151, 44],
    ['#13334f', '#183e56', 176, 40],
    ['#0b2338', '#0c2b41', 201, 27],
    ['#080f1b', '#080f1b', 235, 25],
  ]
  ranges.forEach(([dark, light, base, rise], layer) => {
    let drift = 0
    for (let x = 0; x < w; x++) {
      drift = drift * 0.94 + random() * 2.8 - 1.4
      const t = x / w
      const d = Math.min(1, Math.min(t, 1 - t) * 3.1)
      const peak = Math.sin(x * 0.048 + 7 * layer) + 0.43 * Math.sin(x * 0.122 + layer)
      const y = Math.floor(base + d * rise + peak * 8 + drift)
      rect(x, y, 1, h - y, dark)
      if (layer < 3)
        rect(x, y, 1, Math.max(0, Math.cos(x * 0.048 + 7 * layer) * 9 + random() * 4), light)
      if (layer >= 2 && random() < 0.48) pine(x, y + 2, 4 + random() * (layer - 1) * 6, dark)
    }
  })
  for (const side of [0, 1]) {
    for (let i = 0; i < 22; i++) {
      const dx = random() * 0.19
      pine(
        Math.abs(side - dx) * w,
        249 + random() * 15,
        (1 - dx * 4) * (32 + random() * 110),
        '#080f1b',
      )
    }
  }
}
landscape()
window.addEventListener('resize', landscape)
