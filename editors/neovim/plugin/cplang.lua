-- CP Lang for Neovim 0.11+. Set vim.g.cpl_path before loading the plugin to
-- override the executable. Older servers also provide :Cpl and a debug adapter.
vim.filetype.add({ extension = { cp = 'cp' } })

local function legacy_commands(client, buf)
    vim.api.nvim_buf_create_user_command(buf, 'Cpl', function(opts)
        client:exec_cmd({ title = 'cpl', command = 'cpl.command', arguments = { vim.api.nvim_buf_get_name(buf), unpack(opts.fargs) } })
    end, {
        nargs = '*',
        desc = 'run cpl on this file',
        force = true,
        complete = function(_, line)
            local reply = client:request_sync('cpl/commands', { line = line }, 2000, buf)
            return reply and reply.result or {}
        end,
    })
end

local function legacy_debugger()
    local ok, dap = pcall(require, 'dap')
    if not ok then return end
    dap.adapters.cp = vim.F.if_nil(dap.adapters.cp, { type = 'executable', command = vim.F.if_nil(vim.g.cpl_path, 'cpl'), args = { 'dap' } })
    dap.configurations.cp = vim.F.if_nil(dap.configurations.cp, {
        { type = 'cp', request = 'launch', name = 'Debug this file', program = '${file}', stopOnEntry = true },
        {
            type = 'cp', request = 'launch', name = 'Debug on an input file', program = '${file}',
            input = function() return vim.fn.input('Input file: ', vim.fn.expand('%:p:h') .. '/', 'file') end,
        },
    })
end

local group = vim.api.nvim_create_augroup('cplang', {})
vim.lsp.config('cpl', {
    cmd = { vim.F.if_nil(vim.g.cpl_path, 'cpl'), 'lsp' },
    filetypes = { 'cp' },
    root_markers = { '.git' },
    init_options = { codeLens = true, panel = 'message', formatOnSave = vim.g.cpl_format_on_save ~= false },
    -- The completion menu as you type `.` (Ctrl-X Ctrl-O any time), and `gd` to the definition.
    on_attach = function(c, buf)
        vim.lsp.completion.enable(vim.g.cpl_autocomplete ~= false, c.id, buf, { autotrigger = true })
        vim.keymap.set('n', 'gd', vim.lsp.buf.definition, { buffer = buf, desc = 'cpl: go to definition' })
        local provider = c.server_capabilities.executeCommandProvider
        if provider then
            if vim.tbl_contains(provider.commands, 'cpl.command') then legacy_commands(c, buf) end
            if vim.tbl_contains(provider.commands, 'cpl.exec') then legacy_debugger() end
        end
        if vim.g.cpl_format_on_save ~= false and c:supports_method('textDocument/formatting', buf)
            and not c:supports_method('textDocument/willSaveWaitUntil', buf) then
            vim.api.nvim_clear_autocmds({ group = group, buffer = buf, event = 'BufWritePre' })
            vim.api.nvim_create_autocmd('BufWritePre', {
                group = group, buffer = buf,
                callback = function() vim.lsp.buf.format({ bufnr = buf, id = c.id }) end,
            })
        end
    end,
})
vim.lsp.enable('cpl')
if vim.lsp.codelens.enable then vim.lsp.codelens.enable(true) end

vim.api.nvim_create_autocmd('FileType', {
    pattern = 'cp',
    group = group,
    callback = function(args) pcall(vim.treesitter.start, args.buf, 'cp') end,
})
