let b:did_ftplugin = 1

setlocal commentstring=//\ %s comments=:///,://
setlocal expandtab shiftwidth=4 softtabstop=4
" Quote the compiler separately from arguments. :make expands % before
" passing the path to the shell, including filenames with spaces.
let s:cpl = shellescape(get(g:, 'cpl_path', 'cpl'))
let &l:formatprg = s:cpl . ' fmt -'
let &l:makeprg = s:cpl . ' check %:S'
setlocal errorformat=%Eerror[%.%#]:\ %m,%Wwarning[%.%#]:\ %m,%Z\ \ -->\ %f:%l:%c,%-G%.%#
let b:undo_ftplugin = 'setlocal commentstring< comments< expandtab< shiftwidth< softtabstop< formatprg< makeprg< errorformat<'
