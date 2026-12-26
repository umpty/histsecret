//! A secret never shows up in what the program writes, whatever it looks like.

use proptest::prelude::*;

use crate::common::{Home, Run};

/// Commands with `<S>` where a secret stands, with how it has to be quoted.
const PLACES: [&str; 23] = [
    "echo \"wifi password: <S>\" >> notes",
    "ssh h 'echo \"passphrase = <S>\"'",
    "terraform apply -var='db_password=<S>'",
    "(echo '<S>'; echo '<S>') | passwd bob",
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
        secret in "[QXZ][jvxz]{3}[!#%+=.~^:,&;*?()/|@_-]{0,3}[A-Za-z0-9!#%+=.~^:,&;*?()/|@_-]{4,24}[0-9]",
        other in "( [jvxz]{4,8}){0,2}",
        place in prop::sample::select(&PLACES[..]),
        way in prop::sample::select(&["remove", "mask"][..]),
    ) {
        // Only a place that ends with its quote says that a space belongs to it.
        let other = if place.contains(": <S>\"") || place.contains("'<S>'") { other } else { String::new() };
        let secret = secret + &other;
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
        // A value that could be a name or a word is only possibly a secret.
        let found: Vec<serde_json::Value> =
            runs[1].stdout.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        prop_assert_eq!(found.len(), 3, "{}: {}", command, runs[1].stdout);
        let is_certain = found.iter().any(|line| line["certain"] == true);
        prop_assert_eq!(runs[0].code, Some(i32::from(is_certain)), "{}: {}", command, runs[0].stdout);
        prop_assert_eq!(runs[5].code, Some(0), "{}: {:?} {:?}", command, runs[4], runs[5]);
        for name in home.names() {
            let left = home.text(&name);
            for word in secret.split(' ').filter(|word| !place.contains(word)) {
                prop_assert!(!left.contains(word), "{}: {}", name, left);
            }
        }
    }
}
