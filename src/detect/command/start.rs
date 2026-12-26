//! Where in a command line a program is started: `mysql` in `docker exec db
//! mysql`, and not in `docker run --name mysql`.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::base_name;
use crate::words::Word;

/// Programs that start the one in their arguments, with their options that take
/// a value.
const WRAPPERS: [(&str, &str); 43] = [
    (
        "sudo",
        "-u -g -h -p -C -r -t -D -R -T --user --group --host --prompt --chdir",
    ),
    ("doas", "-u -C"),
    ("env", "-u -C -S --unset --chdir"),
    ("time", "-o -f --output --format"),
    ("timeout", "-s -k --signal --kill-after"),
    ("nice", "-n --adjustment"),
    ("ionice", "-c -n -p"),
    ("chrt", "-p"),
    ("taskset", ""),
    ("nohup", ""),
    ("setsid", ""),
    ("stdbuf", "-i -o -e"),
    ("exec", "-a"),
    ("command", ""),
    ("builtin", ""),
    ("noglob", ""),
    ("caffeinate", "-t -w"),
    ("strace", "-e -o -p -s -u -E"),
    (
        "xargs",
        "-I -n -P -d -L -s -a -E --max-args --max-procs --delimiter --replace --arg-file",
    ),
    ("watch", "-n --interval"),
    ("chroot", ""),
    ("unbuffer", ""),
    ("winpty", ""),
    ("rlwrap", "-a -f -H -s"),
    ("faketime", ""),
    // The program does not run here, and what it would have been given is saved.
    (":", ""),
    ("sshpass", "-p -f -d -P"),
    ("proxychains", "-f"),
    ("proxychains4", "-f"),
    ("torsocks", "-u -p"),
    ("torify", ""),
    ("ltrace", "-e -o -p -s -u -n"),
    ("valgrind", ""),
    ("flock", "-w -E"),
    ("busybox", ""),
    ("numactl", ""),
    ("systemd-run", "-p -u -t --unit --property"),
    ("systemd-inhibit", ""),
    ("firejail", ""),
    ("gosu", ""),
    ("su-exec", ""),
    ("pkexec", "--user"),
    ("parallel", "-j -S --jobs"),
];

/// How many arguments a wrapper has before the program.
const FIRST_ARGUMENTS: [(&str, usize); 7] = [
    ("timeout", 1),
    ("taskset", 1),
    ("chroot", 1),
    ("faketime", 1),
    ("flock", 1),
    ("gosu", 1),
    ("su-exec", 1),
];

const CONTAINERS: [&str; 9] = [
    "docker",
    "podman",
    "nerdctl",
    "docker-compose",
    "podman-compose",
    "kubectl",
    "oc",
    "lxc",
    "incus",
];

/// Options of `docker run` and `docker exec` that stand alone. Every other one
/// takes a value.
const FLAGS: [&str; 24] = [
    "--detach",
    "--init",
    "--interactive",
    "--no-healthcheck",
    "--oom-kill-disable",
    "--privileged",
    "--publish-all",
    "--quiet",
    "--read-only",
    "--rm",
    "--sig-proxy",
    "--tty",
    "--build",
    "--no-deps",
    "--service-ports",
    "--use-aliases",
    "--no-TTY",
    "--stdin",
    "--replace",
    "--remove-orphans",
    "--tls-verify",
    "--no-hosts",
    "--systemd",
    "--quiet-pull",
];

/// Images that start the program of that name with the arguments after them. Those
/// of databases start the server.
const IMAGES: [&str; 6] = ["curl", "skopeo", "crane", "httpie", "vault", "rclone"];

/// Options of ssh that take a value.
const SSH: &str = "-b -c -D -E -e -F -I -i -J -L -l -m -O -o -p -P -Q -R -S -W -w -B";

/// The numbers of the words that are the name of a program that is started.
pub(super) fn starts(words: &[Word]) -> Vec<usize> {
    let mut found = Vec::new();
    look(words, 0, &mut found);
    found
}

/// How a program names another one that it starts.
#[derive(Clone, Copy)]
enum Way {
    /// After its options, of which these take a value, and so many arguments.
    After(&'static str, usize),
    Container,
    Find,
}

/// Every word is looked up, so the names are not searched one by one.
fn way(name: &[u8]) -> Option<Way> {
    static WAYS: OnceLock<HashMap<&[u8], Way>> = OnceLock::new();
    let ways = WAYS.get_or_init(|| {
        let mut ways: HashMap<&[u8], Way> = HashMap::new();
        for (name, valued) in WRAPPERS {
            let skipped = FIRST_ARGUMENTS.iter().find(|(known, _)| *known == name);
            let count = skipped.map_or(0, |(_, count)| *count);
            ways.insert(name.as_bytes(), Way::After(valued, count));
        }
        for name in ["ssh", "mosh", "autossh"] {
            ways.insert(name.as_bytes(), Way::After(SSH, 1));
        }
        for name in CONTAINERS {
            ways.insert(name.as_bytes(), Way::Container);
        }
        for name in ["find", "fd"] {
            ways.insert(name.as_bytes(), Way::Find);
        }
        ways
    });
    ways.get(name).copied()
}

/// Whether the program may start others in a way that is not known here.
pub(super) fn may_start(word: &Word) -> bool {
    !matches!(way(base_name(&word.bytes)), Some(Way::Container))
}

fn look(words: &[Word], from: usize, found: &mut Vec<usize>) {
    let Some(start) = (from..words.len()).find(|at| !is_assignment(&words[*at])) else {
        return;
    };
    if words[start].bytes.starts_with(b"-") {
        return;
    }
    found.push(start);
    let after = start + 1;
    match way(base_name(&words[start].bytes)) {
        Some(Way::After(valued, count)) => {
            if let Some(at) = argument(words, after, count, |option| is_listed(option, valued)) {
                look(words, at, found);
            }
        }
        Some(Way::Container) => container(words, after, found),
        Some(Way::Find) => {
            let runs = |at: &usize| is_listed(&words[*at].bytes, "-exec -execdir -ok -okdir -x -X");
            for at in (after..words.len()).filter(runs) {
                look(words, at + 1, found);
            }
        }
        None => {
            let mut rest = after..words.len();
            let at = rest
                .clone()
                .find(|at| words[*at].bytes == b"--")
                .or_else(|| rest.find(|at| matches!(&words[*at].bytes[..], b"exec" | b"run")));
            if let Some(at) = at {
                look(words, at + 1, found);
            }
        }
    }
}

/// `docker exec NAME program` and `docker run IMAGE program`.
fn container(words: &[Word], from: usize, found: &mut Vec<usize>) {
    let is_verb = |at: &usize| is_listed(&words[*at].bytes, "exec run create shell");
    let Some(verb) = (from..words.len()).find(is_verb) else {
        return;
    };
    if let Some(at) = (verb..words.len()).find(|at| words[*at].bytes == b"--") {
        return look(words, at + 1, found);
    }
    let takes_value = |option: &[u8]| {
        let is_group = option[1..].iter().all(|byte| b"ditPTq".contains(byte));
        !is_group && !FLAGS.iter().any(|flag| flag.as_bytes() == option)
    };
    let Some(at) = argument(words, verb + 1, 0, takes_value) else {
        return;
    };
    let image = base_name(&words[at].bytes);
    if IMAGES.iter().any(|name| name.as_bytes() == image) {
        found.push(at);
    }
    look(words, at + 1, found);
}

/// The argument after `count` others, without options and their values.
fn argument(
    words: &[Word],
    from: usize,
    count: usize,
    takes_value: impl Fn(&[u8]) -> bool,
) -> Option<usize> {
    let mut at = from;
    let mut left = count;
    while let Some(word) = words.get(at) {
        if word.bytes == b"--" {
            return Some(at + 1).filter(|at| *at < words.len());
        }
        if word.bytes.starts_with(b"-") && word.bytes.len() > 1 {
            at += 1 + usize::from(!word.bytes.contains(&b'=') && takes_value(&word.bytes));
        } else if left > 0 {
            left -= 1;
            at += 1;
        } else {
            return Some(at);
        }
    }
    None
}

fn is_listed(word: &[u8], list: &str) -> bool {
    list.split(' ')
        .any(|known| !known.is_empty() && known.as_bytes() == word)
}

fn is_assignment(word: &Word) -> bool {
    let name = word
        .bytes
        .split(|byte| *byte == b'=')
        .next()
        .unwrap_or_default();
    name.len() < word.bytes.len()
        && !name.is_empty()
        && !name[0].is_ascii_digit()
        && name
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::Language::Shell;
    use crate::words::split;

    #[test]
    fn knows_what_is_started_and_what_is_only_named() {
        for (text, expected) in [
            ("mysql -p", vec!["mysql"]),
            ("A=b C=d mysql -p", vec!["mysql"]),
            ("sudo -u mysql mysql -p", vec!["sudo", "mysql"]),
            ("sudo systemctl restart mysql", vec!["sudo", "systemctl"]),
            (
                "time -p env A=b nohup curl x",
                vec!["time", "env", "nohup", "curl"],
            ),
            ("timeout 5 curl x", vec!["timeout", "curl"]),
            (
                "docker run -d --name mysql -p3306:3306 mysql:8",
                vec!["docker"],
            ),
            (
                "docker run --rm --link db mysql:8 mysql -hdb",
                vec!["docker", "mysql"],
            ),
            (
                "docker run --name=curl -it curlimages/curl:8 -u a",
                vec!["docker", "curlimages/curl:8"],
            ),
            ("docker exec -it db mysql -p", vec!["docker", "mysql"]),
            (
                "docker compose exec -T db mysql -p",
                vec!["docker", "mysql"],
            ),
            ("docker stop mysql", vec!["docker"]),
            (
                "kubectl exec -n shop pod/mysql -- mysql -p",
                vec!["kubectl", "mysql"],
            ),
            (
                "kubectl run mysql --image=mysql:8 -- mysql -p",
                vec!["kubectl", "mysql"],
            ),
            ("ssh -i key -p 22 web mysql -p", vec!["ssh", "mysql"]),
            (
                "find . -name mysql -print -exec curl {} +",
                vec!["find", "curl"],
            ),
            ("xargs -n1 -I x curl -u a", vec!["xargs", "curl"]),
            ("op run --env-file=x -- mysql -p", vec!["op", "mysql"]),
            ("apt install mysql -y", vec!["apt"]),
            ("flock -w 5 /l mysql -p", vec!["flock", "mysql"]),
            (": curl -u a", vec![":", "curl"]),
            ("A=b", vec![]),
        ] {
            let line = split(text.as_bytes(), Shell);
            let words = &line.commands[0].words;
            let names: Vec<&str> = starts(words)
                .into_iter()
                .map(|at| std::str::from_utf8(&words[at].bytes).unwrap())
                .collect();
            assert_eq!(names, expected, "{text}");
        }
    }
}
