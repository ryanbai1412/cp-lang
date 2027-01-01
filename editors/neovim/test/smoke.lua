-- nvim --headless --clean -l editors/neovim/test/smoke.lua CPL REPO
-- Load the checkout on current toolchains, the installed package on legacy
-- toolchains. Exercise the editor and the shared matrix through the real LSP.
local cpl, repo = arg[1], arg[2]
vim.g.cpl_path = cpl

local function check(ok, what)
    if not ok then
        io.stderr:write('neovim smoke: ' .. what .. '\n')
        os.exit(1)
    end
end

--- The current buffer's code lenses.
local function code_lenses()
    return vim.tbl_map(function(found) return found.lens end, vim.lsp.codelens.get({ bufnr = 0 }))
end

-- What the server shows (`window/showMessage`), and its answer to each run it was asked for.
local messages, ran = {}, {}
vim.notify = function(message) table.insert(messages, message) end
vim.lsp.handlers['workspace/executeCommand'] = function(err, result)
    table.insert(ran, result or { err = err })
end

--- Runs `start`, waits for the server's answer to the run it asks for, and returns
--- that answer and what the server showed meanwhile.
local function server_runs(what, start)
    messages, ran = {}, {}
    start()
    -- Neovim may hand a `window/showMessage` on after the command's answer.
    check(vim.wait(60000, function() return #ran > 0 end, 100), what .. ' did not finish')
    vim.wait(5000, function() return #messages > 0 end, 50)
    return ran[1], table.concat(messages, '\n')
end

-- A deprecation warning is the plugin speaking an API the next Neovim drops.
vim.deprecate = function(name) check(false, 'deprecated: ' .. name) end

-- The real path, so the server and the client name files alike (macOS's /var is
-- /private/var; Windows's temp folder may be a short 8.3 name).
local dir = vim.fn.tempname()
vim.fn.mkdir(dir, 'p')
dir = vim.fs.normalize(vim.uv.fs_realpath(dir) or dir)
local packaged = vim.system({ cpl, 'setup', '--help' }):wait().code == 0
local plugin = repo .. '/editors/neovim'
if packaged then
    plugin = dir .. '/site/pack/cpl/start/cplang'
    local setup = vim.system({ cpl, 'setup', 'neovim', '--dir', plugin }):wait()
    check(setup.code == 0, 'cpl setup neovim: ' .. (setup.stderr or ''))
end
vim.opt.runtimepath:append(plugin)
vim.cmd('runtime plugin/cplang.lua')
vim.cmd('runtime ftdetect/cp.vim')
check(#vim.api.nvim_get_runtime_file('plugin/cplang.lua', true) == 1, 'the package is not on the path')
vim.cmd('filetype plugin on')
vim.cmd('syntax on')

local file = dir .. '/a.cp'
vim.fn.writefile({ '5' }, dir .. '/i1')
vim.fn.writefile({ 'fn main():', '    let n: Int = read()', '    let s: Str = n', '    print(n + 1)' }, file)
vim.cmd.edit(file)
check(vim.bo.filetype == 'cp', 'filetype is ' .. vim.bo.filetype)
check(vim.bo.commentstring == '// %s', 'commentstring is ' .. vim.bo.commentstring)
if packaged then
    local group = vim.fn.synIDattr(vim.fn.synID(1, 1, 1), 'name')
    check(group == 'cpKeyword', '`fn` highlights as ' .. group)
    group = vim.fn.synIDattr(vim.fn.synID(2, 12, 1), 'name')
    check(group == 'cpType', '`Int` highlights as ' .. group)
end

check(vim.wait(10000, function() return #vim.lsp.get_clients({ bufnr = 0, name = 'cpl' }) > 0 end), 'cpl lsp did not attach')
check(vim.wait(10000, function() return #vim.diagnostic.get(0) > 0 end), 'no diagnostic for `let s: Str = n`')
local diagnostic = vim.diagnostic.get(0)[1]
check(diagnostic.lnum == 2, 'the diagnostic is on line ' .. diagnostic.lnum)

local params = { textDocument = { uri = vim.uri_from_fname(file) }, position = { line = 3, character = 10 } }
local replies = vim.lsp.buf_request_sync(0, 'textDocument/hover', params, 5000) or {}
local hover = ''
for _, reply in pairs(replies) do
    if reply.result then hover = reply.result.contents.value end
end
check(hover:find('let n', 1, true) and hover:find('Int', 1, true), 'hover on `n` is ' .. vim.inspect(hover))
local function request(method, line, character)
    local replies = vim.lsp.buf_request_sync(0, method, {
        textDocument = { uri = vim.uri_from_fname(file) },
        position = { line = line, character = character },
    }, 5000) or {}
    for _, reply in pairs(replies) do
        if reply.result then return reply.result end
    end
end
-- The server filters names by the prefix immediately before the caret.
for _, probe in ipairs({ { 6, 'print' }, { 11, 'n' } }) do
    local items = request('textDocument/completion', 3, probe[1]) or {}
    local labels = vim.tbl_map(function(item) return item.label end, items.items or items)
    check(vim.tbl_contains(labels, probe[2]), 'completion lacks ' .. probe[2] .. ': ' .. vim.inspect(labels))
end
check(vim.bo.omnifunc == 'v:lua.vim.lsp.omnifunc', 'omnifunc is ' .. vim.bo.omnifunc)
-- `gd` on the `n` in `print(n + 1)` jumps to its `let`.
vim.api.nvim_win_set_cursor(0, { 4, 10 })
vim.cmd('normal gd')
check(vim.wait(5000, function() return vim.api.nvim_win_get_cursor(0)[1] == 2 end), 'gd went to ' .. vim.inspect(vim.api.nvim_win_get_cursor(0)))
-- Navigation past `gd`: type definition, implementations, call hierarchy and range formatting.
local main_buf = vim.api.nvim_get_current_buf()
local provider = vim.lsp.get_clients({ bufnr = main_buf, name = 'cpl' })[1].server_capabilities.executeCommandProvider
local legacy = provider and vim.tbl_contains(provider.commands, 'cpl.exec')
if legacy then
    local nav_file = dir .. '/nav.cp'
    vim.fn.writefile({ 'struct Road:', '    to: Int', 'impl Road:', '    fn twice(self) -> Int = self.to * 2',
        'fn far(r: Road) -> Int = r.twice()', 'print( far(Road(to: 3)) )' }, nav_file)
    vim.cmd('edit ' .. nav_file)
    check(vim.wait(10000, function() return #vim.lsp.get_clients({ bufnr = 0 }) > 0 end), 'no LSP client on nav.cp')
    local function ask(method, extra)
        local params = vim.tbl_extend('force', { textDocument = { uri = vim.uri_from_fname(nav_file) } }, extra)
        for _, reply in pairs(vim.lsp.buf_request_sync(0, method, params, 5000) or {}) do
            if reply.result then return reply.result end
        end
    end
    local typedef = ask('textDocument/typeDefinition', { position = { line = 4, character = 25 } })
    check(typedef and typedef.range.start.line == 0, 'type definition is ' .. vim.inspect(typedef))
    local impls = ask('textDocument/implementation', { position = { line = 0, character = 8 } }) or {}
    check(#impls == 1 and impls[1].range.start.line == 2, 'implementations are ' .. vim.inspect(impls))
    local calls = ask('textDocument/prepareCallHierarchy', { position = { line = 4, character = 4 } }) or {}
    check(calls[1] and calls[1].name == 'far', 'call hierarchy item is ' .. vim.inspect(calls))
    local incoming = calls[1] and ask('callHierarchy/incomingCalls', { item = calls[1] }) or {}
    check(#incoming == 1, 'incoming calls are ' .. vim.inspect(incoming))
    local edits = ask('textDocument/rangeFormatting', { range = { start = { line = 5, character = 0 }, ['end'] = { line = 5, character = 5 } } }) or {}
    check(#edits == 1 and edits[1].newText == 'print(far(Road(to: 3)))\n', 'range formatting is ' .. vim.inspect(edits))
end

-- Every request the server answers, from the matrix all editors share.
local matrix = vim.json.decode(table.concat(vim.fn.readfile(repo .. '/editors/lsp-matrix.json'), '\n'))
if legacy then matrix = matrix.legacy end
if not legacy then check(vim.fn.exists(':Cpl') == 0, ':Cpl needs a command provider') end
local matrix_dir = dir .. '/matrix'
vim.fn.mkdir(matrix_dir, 'p')
for name, body in pairs(matrix.files) do
    vim.fn.writefile(vim.split(body, '\n', { plain = true }), matrix_dir .. '/' .. name, 'b')
end
vim.cmd('edit ' .. matrix_dir .. '/main.cp')
local matrix_buf = vim.api.nvim_get_current_buf()
check(vim.wait(10000, function() return #vim.lsp.get_clients({ bufnr = matrix_buf }) > 0 end), 'no LSP client on main.cp')
local client = vim.lsp.get_clients({ bufnr = matrix_buf })[1]
local results = {}
local function earlier(value)
    if type(value) == 'string' and vim.startswith(value, '$result:') then
        local method, key = value:sub(9):match('^(.*):([^:]*)$')
        local found = results[method]
        return tonumber(key) and found[tonumber(key) + 1] or found[key]
    elseif type(value) == 'table' then
        local out = {}
        for k, v in pairs(value) do out[k] = earlier(v) end
        return out
    end
    return value
end
for _, case in ipairs(matrix.requests) do
    local params = earlier(case.params)
    params.textDocument = { uri = vim.uri_from_bufnr(matrix_buf) }
    local reply = client:request_sync(case.method, params, 10000, matrix_buf) or {}
    results[case.method] = reply.result
    local got = vim.json.encode(reply.result == nil and vim.NIL or reply.result)
    local missing = {}
    for _, want in ipairs(case.expect) do
        if not got:find(want, 1, true) then table.insert(missing, want) end
    end
    check(reply.err == nil and #missing == 0, case.method .. ' lacks ' .. vim.inspect(missing) .. ': ' .. vim.inspect(reply.err) .. ' ' .. got)
end
vim.cmd('buffer ' .. main_buf)
if legacy then
    local lenses = {}
    check(vim.wait(10000, function()
        lenses = code_lenses()
        return #lenses > 0
    end, 200), 'no code lenses')
    local run = lenses[1].command
    check(run.title == 'Run on i1' and run.command == 'cpl.exec', 'the first lens is ' .. vim.inspect(run))
    -- The plugin leaves the lens to the server, which runs it and shows what it reports.
    check(vim.lsp.commands['cpl.exec'] == nil, 'the plugin runs cpl.exec itself')
    local cpl_client = vim.lsp.get_clients({ bufnr = 0, name = 'cpl' })[1]
    local answer, said = server_runs('the run lens', function() cpl_client:exec_cmd(run, { bufnr = 0 }) end)
    check(said:find('Str', 1, true) ~= nil, 'the run lens showed no `Str` error: ' .. said .. vim.inspect(answer))

    -- `:Cpl check` runs on the file through the server and completes command names.
    local names = vim.fn.getcompletion('Cpl sub', 'cmdline')
    check(vim.tbl_contains(names, 'submit'), ':Cpl completes sub to ' .. vim.inspect(names))
    answer, said = server_runs(':Cpl check', function() vim.cmd('Cpl check') end)
    check(said:find('a.cp:3', 1, true) ~= nil, ':Cpl check showed no `a.cp:3` error: ' .. said .. vim.inspect(answer))
end

-- Writing a .cp buffer formats it through the server.
local fmt_file = dir .. '/b.cp'
vim.fn.writefile({ 'let  x=1', 'print( x )' }, fmt_file)
vim.cmd.edit(fmt_file)
check(vim.wait(10000, function() return #vim.lsp.get_clients({ bufnr = 0, name = 'cpl' }) > 0 end), 'cpl lsp did not attach to b.cp')
vim.cmd('write')
local written = vim.fn.readfile(fmt_file)
check(vim.deep_equal(written, { 'let x = 1', 'print(x)' }), 'b.cp was written as ' .. vim.inspect(written))

if legacy then
    -- A lint is a warning linked to its page, and its quick fix rewrites the line.
    local lint_file = dir .. '/c.cp'
    vim.fn.writefile({ 'var x = 1', 'x = x + 1', 'print(x)' }, lint_file)
    vim.cmd.edit(lint_file)
    local lint
    check(vim.wait(10000, function()
        for _, d in ipairs(vim.diagnostic.get(0)) do
            if d.code == 'L0210' then lint = d end
        end
        return lint ~= nil
    end), 'no L0210 on `x = x + 1`: ' .. vim.inspect(vim.diagnostic.get(0)))
    local href = vim.tbl_get(lint, 'user_data', 'lsp', 'codeDescription', 'href')
    check(href == 'https://cp-lang.org/lints/L0210', 'L0210 links to ' .. vim.inspect(href))
    local replies = vim.lsp.buf_request_sync(0, 'textDocument/codeAction', {
        textDocument = { uri = vim.uri_from_fname(lint_file) },
        range = lint.user_data.lsp.range,
        context = { diagnostics = { lint.user_data.lsp }, only = { 'quickfix' } },
    }, 5000) or {}
    local titles = {}
    for _, reply in pairs(replies) do
        for _, action in ipairs(reply.result or {}) do
            table.insert(titles, action.title)
            if action.edit and vim.api.nvim_buf_get_lines(0, 1, 2, false)[1] ~= 'x += 1' then
                vim.lsp.util.apply_workspace_edit(action.edit, 'utf-16')
                if vim.api.nvim_buf_get_lines(0, 1, 2, false)[1] ~= 'x += 1' then vim.cmd('silent undo') end
            end
        end
    end
    local fixed = vim.api.nvim_buf_get_lines(0, 1, 2, false)[1]
    check(fixed == 'x += 1', 'no quick fix of ' .. vim.inspect(titles) .. ' writes `x += 1`: ' .. vim.inspect(fixed))
end

-- With the parser built, a .cp buffer highlights through tree-sitter and the shared queries.
local parser_dir = dir .. '/ts'
vim.fn.mkdir(parser_dir .. '/parser', 'p')
local grammar = repo .. '/editors/tree-sitter-cp'
local cc = vim.system({ 'cc', '-O2', '-shared', '-fPIC', '-I', grammar .. '/src', grammar .. '/src/parser.c',
    '-o', parser_dir .. '/parser/cp.so' }):wait()
check(cc.code == 0, 'the parser does not build: ' .. (cc.stderr or ''))
vim.opt.rtp:prepend(parser_dir)
local ts_file = dir .. '/b.cp'
vim.fn.writefile({ 'fn walk(n: Int) -> Int:', '    xs.sort()', '    print("{n}", MOD)' }, ts_file)
vim.cmd.edit(ts_file)
check(vim.treesitter.highlighter.active[vim.api.nvim_get_current_buf()] ~= nil, 'tree-sitter is not highlighting')
-- Neovim 0.11 parses off the main loop; parse now so the captures are there to read.
vim.treesitter.get_parser(0):parse()
local function captures(row, col)
    return vim.tbl_map(function(c) return c.capture end, vim.treesitter.get_captures_at_pos(0, row, col))
end
for _, want in ipairs({ { 0, 0, 'keyword' }, { 0, 3, 'function' }, { 0, 11, 'type' }, { 1, 8, 'function.method.call' },
    { 2, 10, 'string' }, { 2, 17, 'constant' } }) do
    local got = captures(want[1], want[2])
    check(vim.tbl_contains(got, want[3]), ('(%d, %d) captures %s, not %s'):format(want[1], want[2], vim.inspect(got), want[3]))
end
io.stdout:write(('neovim smoke: ok (all %d requests of lsp-matrix.json)\n'):format(#matrix.requests))
os.exit(0)
