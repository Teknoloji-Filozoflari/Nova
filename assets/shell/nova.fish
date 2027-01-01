# fish completion for nova
#
# Kurulum: fish bu dosyayı
#   ~/.local/share/fish/vendor_completions.d/nova.fish  ya da
#   ~/.config/fish/completions/nova.fish
# yolundan kendiliğinden yükler. Üretmek için: nova completions fish

function __nova_tools
    command nova list 2>/dev/null | string replace -r '^([^\t]*)\t([^\t]*).*$' '$1\t$2'
end

function __nova_wants_tool
    set -l tokens (commandline -opc)
    test (count $tokens) -eq 2
end

set -l __nova_commands list ls launch run store install check update updates pick export import completions man help

complete -c nova -f

complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -s h -l help -d 'Kullanım metnini yazar'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -s V -l version -d 'Sürümü yazar'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a list -d 'Kurulu araçları listeler'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a launch -d 'Aracı bu terminalde çalıştırır'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a store -d "Mağaza'da arar"
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a install -d "Mağaza'dan kurar"
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a check -d 'Güvenlik kontrolünün sonucunu yazar'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a update -d 'Bekleyen güncellemeleri listeler'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a pick -d 'Seçtiğin komutu boş dosyaya yazar'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a export -d 'Uygulama listesini ve ayarları yedekler'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a import -d 'Yedeği birleştirir'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a completions -d 'Kabuk tamamlama betiğini yazar'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a man -d 'Man sayfasını yazar'
complete -c nova -n "not __fish_seen_subcommand_from $__nova_commands" -a help -d 'Kullanım metnini yazar'

complete -c nova -n "__fish_seen_subcommand_from list ls" -s a -l all -d 'Kurulu olmayanları ve gizlenenleri de listeler'
complete -c nova -n "__fish_seen_subcommand_from launch run; and __nova_wants_tool" -a "(__nova_tools)"
complete -c nova -n "__fish_seen_subcommand_from store; and not __fish_seen_subcommand_from search" -a search -d "Mağaza'da arar"
complete -c nova -n "__fish_seen_subcommand_from install" -s y -l yes -d 'Onay sormadan kurar'
complete -c nova -n "__fish_seen_subcommand_from check update updates" -l json -d 'JSON yazar'
complete -c nova -n "__fish_seen_subcommand_from export" -l force -d 'Var olan dosyanın üzerine yazar'
complete -c nova -n "__fish_seen_subcommand_from pick export import" -F
complete -c nova -n "__fish_seen_subcommand_from import" -l dry-run -d 'Yalnızca neyin değişeceğini gösterir'
complete -c nova -n "__fish_seen_subcommand_from completions" -a 'bash zsh fish'
