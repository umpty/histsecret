//! Secrets that are known by their place in the command line of a program.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use super::name::{self, Hint};
use super::value::{self, Class};
use super::{Found, Kind};
use crate::words::{Command, Word};

/// Where a program takes a secret.
struct Program {
    names: &'static str,
    /// Options and positions, separated by spaces:
    ///
    /// - `-p` takes the next word or the rest of the same one, `-p^` only the
    ///   rest of the same one, `-p!` only the next word, and `-password` and `--password` the next word
    ///   or what follows `=`.
    /// - `login+2` is the second word that is no option after `login`, and
    ///   `+1` the first after the name of the program.
    /// - `login+=` is every `name=value` after `login`, whatever the name is.
    /// - A sign at the end says which part is secret: all after `:`, `%` or
    ///   `,`, or `~` for `pass:secret` as openssl has it.
    places: &'static str,
    kind: Kind,
}

const fn program(
    names: &'static str,
    places: &'static str,
    id: &'static str,
    title: &'static str,
    replace: &'static str,
) -> Program {
    Program {
        names,
        places,
        kind: Kind { id, title, replace },
    }
}

const DATABASE: &str = "the database server, with a new password for that user";
const ACCOUNT: &str = "the account it belongs to";
const FILE: &str = "encrypt the file again with a new one";
const REGISTRY: &str = "the account at the registry";
const LDAP: &str = "the directory server, with a new password for that entry";

static PROGRAMS: [Program; 47] = [
    program(
        "mysql mysqldump mysqladmin mysqlimport mysqlshow mysqlcheck mysqlslap mysqlbinlog mariadb mariadb-dump mariadb-admin mariadb-import mariadb-show mariadb-check mariadb-binlog mycli mydumper myloader",
        "-p^ --password= --password1= --password2= --password3=",
        "mysql-password",
        "MySQL password",
        DATABASE,
    ),
    program(
        "mongosh mongo mongodump mongorestore mongoexport mongoimport mongostat mongotop",
        "-p --password",
        "mongodb-password",
        "MongoDB password",
        DATABASE,
    ),
    program(
        "redis-cli valkey-cli keydb-cli",
        "-a --pass",
        "redis-password",
        "Redis password",
        "requirepass or the user list of the server",
    ),
    program(
        "sqlcmd bcp osql mssql-cli",
        "-P",
        "mssql-password",
        "SQL Server password",
        DATABASE,
    ),
    program(
        "clickhouse-client cqlsh influx influxdb arangosh couchbase-cli cypher-shell",
        "-p --password -password",
        "database-password",
        "Database password",
        DATABASE,
    ),
    program(
        "curl",
        "-u: --user: -U: --proxy-user: --pass --proxy-pass --oauth2-bearer --tlspassword --proxy-tlspassword --aws-sigv4",
        "curl-password",
        "Password for a web server",
        ACCOUNT,
    ),
    program(
        "http https xh xhs",
        "-a: --auth:",
        "http-password",
        "Password for a web server",
        ACCOUNT,
    ),
    program(
        "wget wget2 aria2c",
        "--password --http-password --ftp-password --proxy-password --http-passwd --ftp-passwd --rpc-secret",
        "http-password",
        "Password for a web server",
        ACCOUNT,
    ),
    program("lftp", "-u,", "ftp-password", "FTP password", ACCOUNT),
    program(
        "ncftp ncftpget ncftpput",
        "-p",
        "ftp-password",
        "FTP password",
        ACCOUNT,
    ),
    program(
        "sshpass",
        "-p",
        "ssh-password",
        "SSH password",
        "passwd on that machine",
    ),
    program(
        "plink pscp psftp",
        "-pw",
        "ssh-password",
        "SSH password",
        "passwd on that machine",
    ),
    program(
        "docker podman nerdctl buildah helm crane oras img regctl",
        "login>-p login>--password",
        "registry-password",
        "Password for a registry",
        REGISTRY,
    ),
    program(
        "skopeo",
        "--creds: --src-creds: --dest-creds: login>-p login>--password --registry-token --src-registry-token --dest-registry-token",
        "registry-password",
        "Password for a registry",
        REGISTRY,
    ),
    program(
        "kubectl oc",
        "secret+= --token --password",
        "kubernetes-secret",
        "Kubernetes secret",
        "the service it is for, and then the secret in the cluster",
    ),
    program(
        "vault bao",
        "login+1",
        "vault-token",
        "Vault token",
        "the Vault server, by revoking the token",
    ),
    program(
        "openssl",
        "-passin~ -passout~ -pass~ -k! -password~ passwd+1",
        "openssl-password",
        "Password of a key or file",
        FILE,
    ),
    program(
        "htpasswd",
        "-b>+3 -cb>+3 -bc>+3 -nb>+2 -bn>+2 -Bb>+3 -bB>+3 -nbB>+2 -Bbn>+2 -bnB>+2 -nBb>+2 -cbB>+3 -Bbc>+3",
        "http-password",
        "Password of a web server",
        "htpasswd without -b, which asks for it",
    ),
    program(
        "ldapsearch ldapmodify ldapadd ldapdelete ldapwhoami ldapcompare ldapmodrdn",
        "-w",
        "ldap-password",
        "LDAP password",
        LDAP,
    ),
    program(
        "ldappasswd",
        "-w -s -a",
        "ldap-password",
        "LDAP password",
        LDAP,
    ),
    program(
        "smbclient smbget rpcclient smbmap smbcacls smbtree",
        "-U% --user% --password",
        "smb-password",
        "SMB password",
        ACCOUNT,
    ),
    program(
        "net",
        "-U% --user%",
        "smb-password",
        "SMB password",
        ACCOUNT,
    ),
    program(
        "rdesktop vncdo",
        "-p",
        "remote-password",
        "Remote desktop password",
        ACCOUNT,
    ),
    program(
        "xfreerdp xfreerdp3 wlfreerdp sdl-freerdp",
        "/p:^",
        "remote-password",
        "Remote desktop password",
        ACCOUNT,
    ),
    program(
        "7z 7za 7zr 7zz rar unrar",
        "-p^ -hp^",
        "archive-password",
        "Password of an archive",
        FILE,
    ),
    program(
        "zip unzip zipcloak",
        "-P",
        "archive-password",
        "Password of an archive",
        FILE,
    ),
    program(
        "gpg gpg2",
        "--passphrase",
        "gpg-passphrase",
        "GPG passphrase",
        "gpg --change-passphrase, which asks for it",
    ),
    program(
        "ssh-keygen",
        "-N -P",
        "ssh-passphrase",
        "Passphrase of a key",
        "ssh-keygen -p, which asks for it",
    ),
    program(
        "keytool jarsigner apksigner",
        "-storepass -keypass -srcstorepass -deststorepass -destkeypass -srckeypass -new",
        "keystore-password",
        "Password of a keystore",
        "keytool -storepasswd, which asks for it",
    ),
    program(
        "security",
        "add-generic-password>-w add-internet-password>-w unlock-keychain>-p create-keychain>-p set-key-partition-list>-k import>-P",
        "keychain-password",
        "Password of a keychain or an item in it",
        ACCOUNT,
    ),
    program(
        "aws",
        "aws_secret_access_key+1 aws_session_token+1 --secret-string --master-user-password --admin-user-password",
        "aws-secret",
        "AWS secret",
        "https://console.aws.amazon.com/iam",
    ),
    program(
        "az",
        "-p --password --account-key --sas-token --connection-string --admin-password",
        "azure-secret",
        "Azure secret",
        "https://portal.azure.com",
    ),
    program(
        "gh",
        "secret>-b secret>--body",
        "github-secret",
        "Secret for GitHub Actions",
        "the service it is for, and then the secret in the repository",
    ),
    program(
        "fly flyctl",
        "secrets+=",
        "flyio-secret",
        "Secret of an app",
        "the service it is for, and then the secret of the app",
    ),
    program(
        "heroku",
        "config:set+=?",
        "heroku-secret",
        "Setting of an app",
        "the service it is for, and then the setting of the app",
    ),
    program(
        "doctl",
        "-t --access-token",
        "digitalocean-token",
        "DigitalOcean token",
        "https://cloud.digitalocean.com/account/api/tokens",
    ),
    program(
        "ngrok",
        "authtoken+1 add-authtoken+1 --authtoken",
        "ngrok-token",
        "ngrok token",
        "https://dashboard.ngrok.com/get-started/your-authtoken",
    ),
    program(
        "tailscale",
        "--authkey --auth-key",
        "tailscale-key",
        "Tailscale key",
        "https://login.tailscale.com/admin/settings/keys",
    ),
    program(
        "cloudflared",
        "--token install+1",
        "cloudflare-key",
        "Cloudflare tunnel token",
        "https://one.dash.cloudflare.com",
    ),
    program(
        "bw",
        "login+2 unlock+1",
        "bitwarden-password",
        "Bitwarden password",
        "https://vault.bitwarden.com",
    ),
    program(
        "twine svn hg",
        "-p^ --password",
        "password",
        "Password",
        ACCOUNT,
    ),
    program(
        "rclone",
        "obscure+1",
        "rclone-password",
        "Password of a remote",
        ACCOUNT,
    ),
    program(
        "nmcli",
        "password+1 wifi-sec.psk+1 802-11-wireless-security.psk+1 802-1x.password+1",
        "wifi-password",
        "Wi-Fi password",
        "the access point",
    ),
    program(
        "networksetup",
        "-setairportnetwork>+3",
        "wifi-password",
        "Wi-Fi password",
        "the access point",
    ),
    program(
        "wpa_passphrase",
        "+2",
        "wifi-password",
        "Wi-Fi password",
        "the access point",
    ),
    program(
        "mosquitto_pub mosquitto_sub mosquitto_rr ipmitool",
        "-P",
        "device-password",
        "Password of a broker or device",
        ACCOUNT,
    ),
    program("mkpasswd", "+1", "password", "Password", ACCOUNT),
];

/// Programs that read a secret from what is piped into them.
const READERS: [(&str, &str, Kind); 10] = [
    (
        "sudo",
        "-S --stdin",
        Kind {
            id: "login-password",
            title: "Password of a user",
            replace: "passwd",
        },
    ),
    (
        "su",
        "",
        Kind {
            id: "login-password",
            title: "Password of a user",
            replace: "passwd",
        },
    ),
    (
        "passwd",
        "--stdin",
        Kind {
            id: "login-password",
            title: "Password of a user",
            replace: "passwd",
        },
    ),
    (
        "chpasswd",
        "",
        Kind {
            id: "login-password",
            title: "Password of a user",
            replace: "passwd",
        },
    ),
    (
        "docker podman nerdctl buildah helm crane skopeo oras",
        "--password-stdin",
        Kind {
            id: "registry-password",
            title: "Password for a registry",
            replace: REGISTRY,
        },
    ),
    (
        "gh",
        "--with-token",
        Kind {
            id: "github-token",
            title: "GitHub token",
            replace: "https://github.com/settings/tokens",
        },
    ),
    (
        "cryptsetup",
        "",
        Kind {
            id: "disk-passphrase",
            title: "Passphrase of a disk",
            replace: "cryptsetup luksChangeKey, which asks for it",
        },
    ),
    (
        "gpg gpg2",
        "--passphrase-fd",
        Kind {
            id: "gpg-passphrase",
            title: "GPG passphrase",
            replace: "gpg --change-passphrase, which asks for it",
        },
    ),
    (
        "kinit",
        "",
        Kind {
            id: "login-password",
            title: "Kerberos password",
            replace: "kpasswd",
        },
    ),
    (
        "smbpasswd",
        "-s",
        Kind {
            id: "smb-password",
            title: "SMB password",
            replace: "smbpasswd",
        },
    ),
];

/// Options that hold a secret in every program.
const OPTIONS: [&str; 22] = [
    "password",
    "passwd",
    "pass",
    "passphrase",
    "token",
    "secret",
    "api-key",
    "apikey",
    "api_key",
    "api-token",
    "auth-token",
    "access-token",
    "secret-key",
    "access-key",
    "secret-access-key",
    "client-secret",
    "private-token",
    "db-password",
    "root-password",
    "admin-password",
    "bearer",
    "authtoken",
];

const OPTION: Kind = Kind {
    id: "option",
    title: "Secret in an option",
    replace: ACCOUNT,
};

/// Words before the name of a program that is not started there.
const NOT_RUN: [&str; 18] = [
    "-iname", "-name", "-path", "disable", "enable", "grep", "install", "man", "pgrep", "pkill",
    "purge", "remove", "restart", "start", "status", "stop", "whereis", "which",
];

/// Where in a word the secret is.
#[derive(Clone, Copy)]
enum Part {
    All,
    After(u8),
    Source,
}

pub(super) fn find(commands: &[Command], found: &mut Vec<Found>) {
    for (at, command) in commands.iter().enumerate() {
        options(command, found);
        settings(command, found);
        for (start, word) in command.words.iter().enumerate() {
            let is_run = start.checked_sub(1).is_none_or(|before| {
                !NOT_RUN
                    .iter()
                    .any(|word| word.as_bytes() == command.words[before].bytes)
            });
            if !is_run {
                continue;
            }
            let name = base_name(&word.bytes);
            for program in programs(name) {
                for place in program.places.split(' ') {
                    let words = &command.words[start + 1..];
                    look(place, words, program, found);
                }
            }
        }
        input(commands, at, found);
    }
}

/// The entries for the name of a program. Every word of every command is looked
/// up, so the names are not searched one by one.
fn programs(name: &[u8]) -> impl Iterator<Item = &'static Program> {
    static NAMES: OnceLock<HashMap<&[u8], Vec<&Program>>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let mut names: HashMap<&[u8], Vec<&Program>> = HashMap::new();
        for program in &PROGRAMS {
            for name in program.names.split(' ') {
                names.entry(name.as_bytes()).or_default().push(program);
            }
        }
        names
    });
    names.get(name).into_iter().flatten().copied()
}

fn is_one_of(name: &[u8], names: &str) -> bool {
    names.split(' ').any(|known| known.as_bytes() == name)
}

fn base_name(word: &[u8]) -> &[u8] {
    let name = word.rsplit(|byte| *byte == b'/').next().unwrap_or(word);
    name.strip_suffix(b".exe").unwrap_or(name)
}

fn look(place: &str, words: &[Word], program: &Program, found: &mut Vec<Found>) {
    let kind = program.kind;
    let (place, words) = match place.split_once('>') {
        Some((before, place)) => match words
            .iter()
            .position(|word| word.bytes == before.as_bytes())
        {
            Some(at) => (place, &words[at + 1..]),
            None => return,
        },
        None => (place, words),
    };
    if let Some((before, number)) = place.split_once('+') {
        return position(before, number, words, kind, found);
    }
    let is_other = |word: &[u8]| {
        program.places.split(' ').any(|other| {
            let other = other.trim_end_matches(['^', '=', ':', '%', ',', '~', '!']);
            other.len() > 2 && word.starts_with(other.as_bytes())
        })
    };
    let (option, part, is_attached) = match place.as_bytes() {
        [.., b'^' | b'='] => (&place[..place.len() - 1], Part::All, true),
        [.., sign @ (b':' | b'%' | b',')] => (&place[..place.len() - 1], Part::After(*sign), false),
        [.., b'~'] => (&place[..place.len() - 1], Part::Source, false),
        [.., b'!'] => (&place[..place.len() - 1], Part::All, false),
        _ => (place, Part::All, false),
    };
    let is_short = option.len() == 2 && option.starts_with('-');
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word.bytes == b"--" {
            break;
        }
        if word.bytes == option.as_bytes() || (is_short && ends_group(&word.bytes, option)) {
            if !is_attached && let Some(next) = words.next() {
                report(next, 0..next.bytes.len(), part, kind, found);
            }
        } else if let Some(rest) = word.bytes.strip_prefix(option.as_bytes()) {
            let start = option.len();
            if rest.starts_with(b"=") && !is_short {
                report(word, start + 1..word.bytes.len(), part, kind, found);
            } else if place.ends_with('^')
                || (is_short && !place.ends_with('!') && !is_other(&word.bytes))
            {
                report(word, start..word.bytes.len(), part, kind, found);
            }
        }
    }
}

/// `-sSu` is `-s -S -u` in curl, and the next word belongs to the last.
fn ends_group(word: &[u8], option: &str) -> bool {
    const WITHOUT_VALUE: &[u8] = b"sSkLvifgnNOIGjJ0246#";
    option == "-u"
        && word.len() > 2
        && word.starts_with(b"-")
        && word.ends_with(b"u")
        && word[1..word.len() - 1]
            .iter()
            .all(|byte| WITHOUT_VALUE.contains(byte))
}

fn position(before: &str, number: &str, words: &[Word], kind: Kind, found: &mut Vec<Found>) {
    let words = if before.is_empty() {
        words
    } else {
        match words
            .iter()
            .position(|word| word.bytes == before.as_bytes())
        {
            Some(at) => &words[at + 1..],
            None => return,
        }
    };
    if number.starts_with('=') {
        for word in words {
            let Some(at) = word
                .bytes
                .iter()
                .rposition(|byte| *byte == b'=')
                .and_then(|_| {
                    let from = usize::from(word.bytes.starts_with(b"--from-literal=")) * 15;
                    word.bytes[from..]
                        .iter()
                        .position(|byte| *byte == b'=')
                        .map(|at| from + at)
                })
            else {
                continue;
            };
            let name = &word.bytes[..at];
            if name.starts_with(b"--") && !name.starts_with(b"--from-literal=") {
                continue;
            }
            let before = found.len();
            report(word, at + 1..word.bytes.len(), Part::All, kind, found);
            if number.ends_with('?') {
                found[before..]
                    .iter_mut()
                    .for_each(|found| found.is_certain = false);
            }
        }
        return;
    }
    let Ok(number) = number.parse::<usize>() else {
        return;
    };
    let is_argument = |at: &usize| {
        let has_value = |word: &Word| word.bytes == b"-salt" || word.bytes == b"-in";
        !words[*at].bytes.starts_with(b"-")
            && !at
                .checked_sub(1)
                .is_some_and(|before| has_value(&words[before]))
    };
    if let Some(at) = (0..words.len()).filter(is_argument).nth(number - 1) {
        report(&words[at], 0..words[at].bytes.len(), Part::All, kind, found);
    }
}

fn report(word: &Word, range: Range<usize>, part: Part, kind: Kind, found: &mut Vec<Found>) {
    let value = &word.bytes[range.clone()];
    let range = match part {
        Part::All => range,
        Part::After(sign) => match value.iter().position(|byte| *byte == sign) {
            Some(at) => range.start + at + 1..range.end,
            None => return,
        },
        Part::Source => match value.strip_prefix(b"pass:") {
            Some(_) => range.start + 5..range.end,
            None => return,
        },
    };
    add(word, &range, kind, found);
}

fn add(word: &Word, range: &Range<usize>, kind: Kind, found: &mut Vec<Found>) {
    if range.is_empty() {
        return;
    }
    let class = value::classify(&word.bytes[range.clone()], word.literal(range));
    if class != Class::Nothing {
        found.push(Found {
            place: word.typed(range),
            kind,
            is_certain: class > Class::Weak,
        });
    }
}

/// `--password secret` and `--token=secret` of any program.
fn options(command: &Command, found: &mut Vec<Found>) {
    let mut words = command.words.iter().skip(1).peekable();
    while let Some(word) = words.next() {
        let Some((option, dashes)) = option(&word.bytes) else {
            continue;
        };
        let name_length = option
            .iter()
            .position(|byte| *byte == b'=')
            .unwrap_or(option.len());
        let is_known = OPTIONS.iter().any(|known| {
            known
                .as_bytes()
                .eq_ignore_ascii_case(&option[..name_length])
        });
        if !is_known {
            continue;
        }
        let (word, range) = if name_length < option.len() {
            (word, name_length + dashes + 1..word.bytes.len())
        } else {
            match words.peek() {
                Some(next) if !next.bytes.starts_with(b"-") => (*next, 0..next.bytes.len()),
                _ => continue,
            }
        };
        if range.is_empty() {
            continue;
        }
        let class = value::classify(&word.bytes[range.clone()], word.literal(&range));
        if class != Class::Nothing {
            let is_certain = class == Class::Strong;
            found.push(Found {
                place: word.typed(&range),
                kind: OPTION,
                is_certain,
            });
        }
    }
}

/// A long option without its dashes, and how many there were. PowerShell and
/// Java use one. openssl has `-pass`, where a source of the password follows.
fn option(word: &[u8]) -> Option<(&[u8], usize)> {
    match word.strip_prefix(b"--") {
        Some(option) => Some((option, 2)),
        None => word
            .strip_prefix(b"-")
            .filter(|option| {
                option.len() > 2 && !option.starts_with(b"pass:") && *option != b"pass"
            })
            .map(|option| (option, 1)),
    }
}

/// `npm config set //registry/:_authToken secret`.
fn settings(command: &Command, found: &mut Vec<Found>) {
    let words = &command.words;
    let Some(start) = words
        .iter()
        .position(|word| word.bytes == b"set" || word.bytes == b"config")
        .filter(|at| *at > 0)
    else {
        return;
    };
    for pair in words[start + 1..].windows(2) {
        let [name, value] = pair else { continue };
        let is_value = !value.bytes.is_empty() && !value.bytes.starts_with(b"-");
        if is_value && name::hint(&name.bytes) == Some(Hint::Clear) {
            let range = 0..value.bytes.len();
            let class = value::classify(&value.bytes, value.literal(&range));
            if class == Class::Strong {
                found.push(Found {
                    place: value.typed(&range),
                    kind: OPTION,
                    is_certain: true,
                });
            }
        }
    }
}

/// `echo secret | program` and `program <<< secret`.
fn input(commands: &[Command], at: usize, found: &mut Vec<Found>) {
    let command = &commands[at];
    let Some(kind) = reads_secret(command) else {
        return;
    };
    let is_list = command
        .words
        .iter()
        .any(|word| base_name(&word.bytes) == b"chpasswd");
    let part = if is_list {
        Part::After(b':')
    } else {
        Part::All
    };
    if let Some(word) = &command.input {
        report(word, 0..word.bytes.len(), part, kind, found);
    }
    let Some(before) = at
        .checked_sub(1)
        .map(|at| &commands[at])
        .filter(|before| before.is_piped)
    else {
        return;
    };
    let is_print = before
        .words
        .first()
        .is_some_and(|word| [&b"echo"[..], b"printf", b"print"].contains(&base_name(&word.bytes)));
    if is_print
        && before.words.len() > 1
        && let Some(last) = before.words.last()
    {
        let end = last
            .bytes
            .strip_suffix(b"\\n")
            .map_or(last.bytes.len(), <[u8]>::len);
        report(last, 0..end, part, kind, found);
    }
}

fn reads_secret(command: &Command) -> Option<Kind> {
    let words = &command.words;
    READERS.iter().find_map(|(names, options, kind)| {
        let at = words
            .iter()
            .position(|word| is_one_of(base_name(&word.bytes), names))?;
        let has_option = options.is_empty()
            || words[at..]
                .iter()
                .any(|word| is_one_of(&word.bytes, options));
        has_option.then_some(*kind)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_of_every_program_can_be_read() {
        for program in &PROGRAMS {
            for place in program.places.split(' ') {
                let place = place.rsplit('>').next().unwrap();
                match place.split_once('+') {
                    Some((_, number)) => {
                        assert!(number.starts_with('=') || number.parse::<usize>().unwrap() > 0);
                    }
                    None => assert!(place.starts_with(['-', '/']), "{place}"),
                }
            }
        }
    }
}
