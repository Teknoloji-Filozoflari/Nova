if status is-interactive
  function __nova_pick
    set -l file (mktemp); or return
    set -l picked
    command nova pick $file </dev/tty >/dev/tty; and set picked (cat $file)
    command rm -f $file
    commandline -i -- (string join \n -- $picked)
    commandline -f repaint
  end
  if not bind --user \cg >/dev/null 2>&1
    bind \cg __nova_pick
    bind -M insert \cg __nova_pick
  end
end
