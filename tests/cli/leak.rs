//! A secret never shows up in what the program writes, whatever it looks like.

use proptest::prelude::*;

use crate::common::{Home, Run};

/// Commands with `<S>` where a secret stands, with how it has to be quoted.
const PLACES: [&str; 19] = [
    "curl -d 'user=a&password=<S>&page=2' https://api.corp.io",
    "curl 'https://api.corp.io/a?api_key=<S>'",
    "mount -o 'username=a,password=<S>' //nas/a /mnt",
    "export DB_PASSWORD='<S>'",
    "mysql -uroot -p'<S>' shop",
    "mysql -uroot --password='<S>' shop",
    "curl -u 'me:<S>' https://api.corp.io/a",
    "curl -H 'Authorization: Bearer <S>' https://api.corp.io",
    "curl -d '{\"password\":\"<S>\"}' https://api.corp.io",
    "sshpass -p '<S>' ssh web",
    "echo '<S>' | sudo -S ls",
    "redis-cli -a '<S>' ping",
    "ssh web \"mysql -p'<S>' shop\"",
    "tool --token '<S>' && echo '<S>'",
    "docker login -u me -p '<S>'",
    "htpasswd -bc f bob '<S>'",
    "openssl enc -k '<S>' -in a",
    "kubectl create secret generic a --from-literal=b='<S>'",
    "psql 'postgresql://app:<S>@db/app'",
];

/// No four characters of the secret in a row, unless the command has them too.
fn assert_hidden(run: &Run, secret: &str, command: &str) {
    let own = command.replace("<S>", "") + " in this command: ";
    for text in [&run.stdout, &run.stderr] {
        for part in secret.as_bytes().windows(4) {
            let part = String::from_utf8_lossy(part);
            assert!(
                !text.contains(&*part) || own.contains(&*part),
                "{part} of {secret} in {text}"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn no_part_of_a_secret_is_ever_written(
        secret in "[A-Z][a-z]{3}[!#%+=.~^:,&;*?()/|@_-]{0,3}[A-Za-z0-9!#%+=.~^:,&;*?()/|@_-]{4,24}[0-9]",
        place in prop::sample::select(&PLACES[..]),
        way in prop::sample::select(&["remove", "mask"][..]),
    ) {
        let command = place.replace("<S>", &secret);
        let fish = command.replace('\\', "\\\\");
        let home = Home::with(&[
            (".bash_history", &format!("ls\n{command}\ncd\n")),
            (".zsh_history", &format!(": 1700000000:0;{command}\n: 1700000001:0;cd\n")),
            (".local/share/fish/fish_history", &format!("- cmd: {fish}\n  when: 1700000000\n")),
        ]);
        let runs = [
            home.run(&["find"]),
            home.run(&["find", "--json"]),
            home.run(&["remove", "--dry-run", "--possible"]),
            home.run_with_input(&["check", "--program", "zsh"], command.as_bytes()),
            home.run(if way == "mask" {
                &["remove", "--possible", "--yes", "--mask"]
            } else {
                &["remove", "--possible", "--yes"]
            }),
            home.run(&["find"]),
        ];
        for run in &runs {
            assert_hidden(run, &secret, place);
        }
        prop_assert_eq!(runs[0].code, Some(1), "{}: {}", command, runs[0].stdout);
        prop_assert_eq!(runs[5].code, Some(0), "{}: {:?} {:?}", command, runs[4], runs[5]);
        for name in home.names() {
            let left = home.text(&name);
            prop_assert!(!left.contains(&secret), "{}: {}", name, left);
        }
    }
}
