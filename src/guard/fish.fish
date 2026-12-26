if string match --quiet --regex '^[1-3]\.' $version
    echo "histsecret: this fish cannot keep a command out of its history, version 4.0 and later can" >&2
else
    # Reading these settings again finds the function of the last time.
    if functions --query fish_should_add_to_history; and not functions fish_should_add_to_history | string match --quiet '*_histsecret_check*'
        functions --erase _histsecret_others
        functions --copy fish_should_add_to_history _histsecret_others
    end
    function _histsecret_check
        command --query histsecret; or return 0
        builtin printf '%s' $argv[1] | command histsecret check --program fish
        test $status -ne 1
    end
    function fish_should_add_to_history
        if functions --query _histsecret_others
            _histsecret_others $argv; or return 1
        else if string match --quiet --regex '^\s' -- $argv[1]
            return 1
        end
        _histsecret_check $argv[1]
    end
end
