-- Self-contained demo theme. No plugin downloads or special fonts.
vim.opt.runtimepath:prepend(vim.env.DEMO_ROOT)
vim.o.shell = '/bin/sh'
vim.o.termguicolors = true
vim.o.number = true
vim.o.signcolumn = 'yes'
vim.o.cursorline = true
vim.o.splitbelow = true
vim.o.showmode = false
vim.o.laststatus = 2
vim.o.showtabline = 2
vim.o.tabline = '%#Accent#  N  %#TabLineSel#  %1T%{fnamemodify(bufname(winbufnr(1)),":t")}  %T%#TabLineFill#%=%#TabLine#  Neordr  /  default  '
vim.o.statusline = '%#Accent#  %{&buftype=="terminal"?"TERM":"CODE"}  %*  %{&buftype=="terminal"?"managed shell":expand("%:t")}%m%=%y  %l:%c  '
vim.cmd('filetype on')
vim.cmd('syntax enable')
local palette = {
  Normal = {'d9e6f0','101924'}, LineNr = {'798ca2'}, CursorLine = {nil,'192939'},
  CursorLineNr = {'81f5cc'}, SignColumn = {nil,'101924'}, Comment = {'90a5be'},
  Statement = {'d4a6ff'}, Identifier = {'85d4ff'}, Function = {'86ccff'},
  Constant = {'ffbd91'}, String = {'a3e6bb'}, Type = {'7fe5dc'}, Special = {'ffc996'},
  PreProc = {'d4a6ff'}, Accent = {'0a2224','80e7c3'}, StatusLine = {'e0eeff','25394b'},
  StatusLineNC = {'bcd0df','213143'}, TabLineSel = {'a8f5da','1c3443'},
  TabLineFill = {nil,'0d151f'}, TabLine = {'a2b6c7','0d151f'},
}
for group, colors in pairs(palette) do
  vim.api.nvim_set_hl(0, group, {
    fg = colors[1] and '#' .. colors[1], bg = colors[2] and '#' .. colors[2],
    bold = group == 'Accent' or group == 'Function',
  })
end
vim.api.nvim_create_autocmd('TermOpen', {callback = function()
  vim.wo.number = false
  vim.wo.cursorline = false
  vim.wo.signcolumn = 'no'
end})
assert(require('neordr').setup({bin = vim.env.DEMO_ROOT .. '/target/debug/neordr', session = vim.env.DEMO_WORKSPACE}))
