# What Tab and the launcher suggest after `helios`. Copy it to ~/.config/fish/completions/
complete -c helios -f
complete -c helios -n __fish_use_subcommand -a set -d 'change it everywhere'
complete -c helios -n __fish_use_subcommand -a get -d 'show it'
complete -c helios -n __fish_use_subcommand -a why -d 'who set it, and which programs follow'
complete -c helios -n __fish_use_subcommand -a undo -d 'take back the last change'
complete -c helios -n __fish_use_subcommand -a history -d 'all changes'
complete -c helios -n __fish_use_subcommand -a check -d "which programs don't have it"
complete -c helios -n __fish_use_subcommand -a find -d 'settings that have to do with a word'
complete -c helios -n __fish_use_subcommand -a apply -d 'use the settings file now'
complete -c helios -n __fish_use_subcommand -a watch -d 'apply the file whenever you save it'

set -l names '__fish_seen_subcommand_from set get why; and test (count (commandline -opc)) = 2'
complete -c helios -n $names -a accent -d 'a color'
complete -c helios -n $names -a font -d 'a font you have installed'
complete -c helios -n $names -a font_size -d 'its size'
complete -c helios -n $names -a cursor -d 'the theme of the mouse cursor'
complete -c helios -n $names -a sounds -d 'system sounds, on or off'
complete -c helios -n $names -a sound_volume -d 'how loud they are, 0 to 100'
complete -c helios -n $names -a theme -d 'the colors of everything'
complete -c helios -n $names -a file_picker -d 'which window opens when an app asks for a file'
complete -c helios -n $names -a startup -d 'what starts when you log in'

complete -c helios -n '__fish_seen_subcommand_from set; and test (count (commandline -opc)) = 3; and __fish_seen_subcommand_from theme' -a '(path basename ~/Settings/themes/*)' -d 'a theme'
