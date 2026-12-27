//! Which programs take a secret, and where.

use super::super::Kind;

/// Where a program takes a secret.
pub(super) struct Program {
    pub(super) names: &'static str,
    /// Options and positions, separated by spaces:
    ///
    /// - `-p` takes the next word or the rest of the same one, `-p^` only the
    ///   rest of the same one, `-p!` only the next word, and `-password` and `--password` the next word
    ///   or what follows `=`.
    /// - `login+2` is the second word that is no option after `login`, and
    ///   `+1` the first after the name of the program.
    /// - `login+=` is every `name=value` after `login`, whatever the name is, with
    ///   `literal` only in `--from-literal`, and with `?` never certain.
    /// - `+1/` and `+1:` are the password in `user/password@server`.
    /// - `+1!` is no secret when it is `name=value`, and `+1?` is only certain
    ///   when it looks like one.
    /// - `set>key+1` is `key+1` after `set`.
    /// - A sign at the end says which part is secret: all after `:`, `%` or
    ///   `,`, `;` for what has no names and values of its own, or `~` for `pass:secret` as openssl has it.
    pub(super) places: &'static str,
    pub(super) kind: Kind,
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
pub(super) const ACCOUNT: &str = "the account it belongs to";
pub(super) const FILE: &str = "encrypt the file again with a new one";
pub(super) const REGISTRY: &str = "the account at the registry";
pub(super) const LDAP: &str = "the directory server, with a new password for that entry";

pub(super) static PROGRAMS: [Program; 52] = [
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
        "-u: --user: -U: --proxy-user: --pass --proxy-pass --oauth2-bearer --tlspassword --proxy-tlspassword",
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
        "secret+=literal --token --password",
        "kubernetes-secret",
        "Kubernetes secret",
        "the service it is for, and then the secret in the cluster",
    ),
    program(
        "vault bao",
        "login+1!",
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
        "set>aws_secret_access_key+1 set>aws_session_token+1 --secret-string --master-user-password --admin-user-password",
        "aws-secret",
        "AWS secret",
        "https://console.aws.amazon.com/iam",
    ),
    program(
        "az",
        "login>-p login>--password sql>-p mysql>-p postgres>-p --account-key --sas-token --connection-string; --admin-password",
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
    program("twine", "-p --password", "password", "Password", ACCOUNT),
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
    program(
        "sqlplus sqlplus64 sqlcl sqlldr expdp impdp",
        "+1/",
        "oracle-password",
        "Oracle password",
        DATABASE,
    ),
    program(
        "psexec.py wmiexec.py smbexec.py atexec.py dcomexec.py secretsdump.py smbclient.py mssqlclient.py GetUserSPNs.py GetNPUsers.py GetADUsers.py lookupsid.py impacket-psexec impacket-wmiexec impacket-smbexec impacket-secretsdump impacket-smbclient impacket-mssqlclient impacket-GetUserSPNs",
        "+1:",
        "smb-password",
        "SMB password",
        ACCOUNT,
    ),
    program(
        "useradd usermod",
        "-p --password",
        "login-password",
        "Password of a user",
        "passwd",
    ),
    program(
        "snmpwalk snmpget snmpgetnext snmpset snmpbulkwalk snmpbulkget snmpstatus snmptable",
        "-c -A -X",
        "device-password",
        "Password of a broker or device",
        ACCOUNT,
    ),
    program(
        "rabbitmqctl",
        "add_user+2 change_password+2",
        "broker-password",
        "Password of a user of RabbitMQ",
        "rabbitmqctl change_password",
    ),
    program("mkpasswd", "+1?", "password", "Password", ACCOUNT),
];

/// Programs that read a secret from what is piped into them.
pub(super) const READERS: [(&str, &str, Kind); 10] = [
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
        "",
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
pub(super) const OPTIONS: [&str; 23] = [
    "certificate-key",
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

pub(super) const OPTION: Kind = Kind {
    id: "option",
    title: "Secret in an option",
    replace: ACCOUNT,
};

pub(super) const SESSION: Kind = Kind {
    id: "session-cookie",
    title: "Cookie of a session",
    replace: "the web site, by logging out",
};

pub(super) const LOGIN: Kind = Kind {
    id: "login-password",
    title: "Password of a user",
    replace: "passwd",
};
