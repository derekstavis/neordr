-- Read the rendered source rows and the effective syntax colors in the editor split.
vim.cmd('redraw!')
return vim.api.nvim_win_call(vim.fn.win_getid(1), function()
  local rows = {}
  for n = 1, math.min(8, vim.api.nvim_buf_line_count(0)) do
    local row = {}
    local source = vim.fn.getline(n)
    for col = 1, #source do
      local id = vim.fn.synIDtrans(vim.fn.synID(n, col, 1))
      local color = vim.fn.synIDattr(id, 'fg#')
      if #row == 0 or row[#row][1] ~= color then table.insert(row, {color, ''}) end
      row[#row][2] = row[#row][2] .. source:sub(col, col)
    end
    table.insert(rows, row)
  end
  return vim.json.encode(rows)
end)
