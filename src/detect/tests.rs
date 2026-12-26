use super::*;
use crate::program::Language::{Code, Fish, PowerShell, Redis, Shell, Sql};

/// Commands with `<S>` in the place of a secret.
const SECRETS: &[(Language, &str)] = &[
    (Shell, "export DB_PASSWORD=<S>"),
    (Shell, "DB_PASSWORD='<S>' ./run.sh"),
    (Shell, "export API_KEY=\"<S>\" OTHER=1"),
    (Shell, "mysql -uroot -p<S> shop"),
    (
        Shell,
        "mysqldump --user=root --password=<S> shop > dump.sql",
    ),
    (Shell, "docker exec -it db mysql -uroot -p<S>"),
    (Shell, ": mysql -uroot -p<S>"),
    (Shell, "#mysql -uroot -p<S>"),
    (Shell, "ls # curl -u me:<S> https://api.corp.io"),
    (Shell, "sshpass -f file ssh web 'mysql -uroot -p<S>'"),
    (
        Shell,
        "docker run -e MYSQL_ROOT_PASSWORD=<S> -p 3306:3306 mysql",
    ),
    (Shell, "docker login -u me -p <S> registry.example.org"),
    (Shell, "echo <S> | docker login -u me --password-stdin"),
    (Shell, "echo '<S>' | sudo -S apt update"),
    (Shell, "echo 'me:<S>' | sudo chpasswd"),
    (Shell, "printf '%s\\n' <S> | gh auth login --with-token"),
    (Shell, "printf 'password=%s\\n' '<S>' > f"),
    (Shell, "printf 'user=%s password=%s\\n' ada <S>"),
    (Shell, "printf '%s:%s\\n' ada <S> | chpasswd"),
    (Shell, "printf -- '{\"password\":\"%s\"}' <S>"),
    (Shell, "printf 'user %s %s\\n' a1 b2 c3 d4 password=<S>"),
    (
        Shell,
        "curl -d {\\\"password\\\": \\\"<S>\\\"} https://corp.io",
    ),
    (
        Shell,
        "vault login -method=userpass username=ada password=<S>",
    ),
    (Shell, "twine upload -u ada -p <S> dist/a"),
    (Shell, "rabbitmqctl add_user ada <S>"),
    (Shell, "sudo -S ls <<< '<S>'"),
    (Shell, "curl -u me:<S> https://api.corp.io/v1"),
    (Shell, "curl -sSu 'me:<S>' https://api.corp.io/v1"),
    (
        Shell,
        "curl -H 'Authorization: Bearer <S>' https://api.corp.io",
    ),
    (Shell, "curl -H \"X-Api-Key: <S>\" https://api.corp.io"),
    (Shell, "curl -H 'PRIVATE-TOKEN: <S>' https://git.corp.io"),
    (
        Shell,
        "curl -d '{\"user\":\"bob\",\"password\":\"<S>\"}' https://api.corp.io",
    ),
    (
        Shell,
        "curl -d \"{\\\"password\\\":\\\"<S>\\\"}\" https://api.corp.io",
    ),
    (Shell, "curl 'https://api.corp.io/v1?user=7&api_key=<S>'"),
    (
        Shell,
        "curl 'https://api.corp.io/v1?access_token=<S>&page=2'",
    ),
    (Shell, "git clone https://me:<S>@git.corp.io/app.git"),
    (Shell, "psql postgresql://app:<S>@db.corp.io/app"),
    (Shell, "PGPASSWORD=<S> psql -h db.corp.io"),
    (Shell, "sshpass -p <S> ssh root<S>10.0.0.4"),
    (Shell, "sshpass -p'<S>' ssh root<S>10.0.0.4"),
    (Shell, "ssh web 'mysql -p<S> shop'"),
    (Shell, "bash -c \"export TOKEN=<S>; ./deploy\""),
    (Shell, "x=$(curl -u me:<S> https://api.corp.io)"),
    (Shell, "redis-cli -h cache -a <S> ping"),
    (Shell, "mongosh --host db -u root -p <S>"),
    (Shell, "openssl enc -aes-256-cbc -k <S> -in a"),
    (Shell, "openssl rsa -in a.key -passin pass:<S>"),
    (Shell, "ldapsearch -x -D cn=admin -w <S> -b dc=x"),
    (Shell, "smbclient //nas/share -U bob%<S>"),
    (Shell, "7z a -p<S> x.7z dir"),
    (Shell, "zip -r -P <S> x.zip dir"),
    (Shell, "gpg --batch --passphrase <S> -c file"),
    (
        Shell,
        "kubectl create secret generic db --from-literal=password=<S>",
    ),
    (
        Shell,
        "kubectl create secret generic db --from-literal=conn=<S>",
    ),
    (Shell, "aws configure set aws_secret_access_key <S>"),
    (Shell, "AWS_SECRET_ACCESS_KEY=<S> aws s3 ls"),
    (Shell, "vault login <S>"),
    (Shell, "htpasswd -b -c .htpasswd bob <S>"),
    (Shell, "htpasswd -bc .htpasswd bob <S>"),
    (Shell, "nmcli dev wifi connect home password <S>"),
    (
        Shell,
        "mount -t cifs //nas/x /mnt -o username=bob,password=<S>,uid=1000",
    ),
    (Shell, "npm config set //registry.npmjs.org/:_authToken <S>"),
    (Shell, "npm config set //registry.npmjs.org/:_authToken=<S>"),
    (Shell, "wget --http-password=<S> https://corp.io/x"),
    (Shell, "wp user create bob b@corp.io --user_pass=<S>"),
    (Shell, "ansible-playbook x.yml -e ansible_become_pass=<S>"),
    (Shell, "mvn deploy -Drepo.password=<S>"),
    (Shell, "keytool -list -storepass <S> -keystore k.jks"),
    (Shell, "./tool --token <S> --verbose"),
    (Shell, "./tool --client-secret=<S>"),
    (Shell, "sqlcmd -S db -U sa -P <S>"),
    (
        Shell,
        "sqlcmd -S 'Server=db;User=sa;Password=<S>;Encrypt=no'",
    ),
    (Shell, "mysql -e \"CREATE USER bob IDENTIFIED BY '<S>'\""),
    (Shell, "cat > .env <<EOF\nDB_PASSWORD=<S>\nEOF"),
    (Shell, "ls # old password=<S>"),
    (Shell, "xfreerdp /u:bob /p:<S> /v:host"),
    (Shell, "tailscale up --authkey <S>"),
    (Shell, "terraform apply -var=\"db_password=<S>\""),
    (Shell, "terraform apply -var 'db_password=<S>'"),
    (Shell, "sqlplus scott/<S>@orcl"),
    (Shell, "sqlplus -s scott/<S>"),
    (Shell, "printf '<S>\\n<S>\\n' | passwd bob"),
    (Shell, "echo -e '<S>\\n<S>' | sudo passwd bob"),
    (Shell, "echo '<S>' | tr -d x | sudo -S ls"),
    (Shell, "useradd -m -p '<S>' bob"),
    (Shell, "snmpwalk -v2c -c <S> 10.0.0.1"),
    (
        Shell,
        "expect -c 'spawn ssh a; expect \"assword:\"; send \"<S>\\r\"; interact'",
    ),
    (Shell, "export GHTOKEN=<S>"),
    (Shell, "curl -b \"PHPSESSID=<S>\" https://corp.io"),
    (
        Shell,
        "curl -H 'Cookie: lang=nl; sid=<S>; a=b' https://corp.io",
    ),
    (Shell, "psexec.py corp/ada:<S>@10.0.0.1"),
    (Shell, "impacket-secretsdump 'corp/ada:<S>@10.0.0.1'"),
    (Shell, "docker exec -it mysql mysql -uroot -p<S>"),
    (
        Shell,
        "docker run --rm --name mysql mysql:8 mysql -hdb -p<S>",
    ),
    (
        Shell,
        "docker run --rm curlimages/curl -u me:<S> https://corp.io",
    ),
    (Shell, "docker compose exec -T db mysql -p<S>"),
    (Shell, "kubectl exec -n shop pod/db -- mysql -p<S>"),
    (
        Shell,
        "kubectl run mysql --image=mysql:8 -it --rm -- mysql -p<S>",
    ),
    (Shell, "sudo -u mysql mysql -p<S>"),
    (Shell, "timeout 10 mysql -p<S>"),
    (Shell, "az login -u ada -p <S>"),
    (Shell, "az postgres server create -u ada -p <S>"),
    (Shell, "helm install app chart --set auth.password=<S>"),
    (
        Shell,
        "helm install app chart --set auth.user=a,auth.password=<S>",
    ),
    (Shell, "password: <S>"),
    (Shell, "  db_password = \"<S>\""),
    (Shell, "- password: <S>"),
    (Shell, "echo '<password><S></password>' > settings.xml"),
    (Fish, "set -gx API_TOKEN <S>"),
    (Fish, "set -x API_TOKEN '<S>'"),
    (PowerShell, "$env:API_TOKEN = \"<S>\""),
    (PowerShell, "$password = '<S>'"),
    (PowerShell, "Connect-Thing -Password '<S>' -User bob"),
    (Sql, "ALTER USER app WITH PASSWORD '<S>';"),
    (Sql, "create user bob identified by '<S>';"),
    (Sql, "SET PASSWORD FOR 'bob'@'%' = '<S>';"),
    (Sql, "SET PASSWORD = PASSWORD('<S>');"),
    (Sql, "PRAGMA key = '<S>';"),
    (Sql, "UPDATE settings SET api_key='<S>' WHERE id=1;"),
    (Sql, "\\c postgresql://app:<S>@db.corp.io/app"),
    (Sql, "ATTACH DATABASE 'a.db' AS a KEY '<S>';"),
    (Code, "headers.set('Authorization', 'Bearer <S>')"),
    (Sql, "\\connect host=db user=app password=<S>"),
    (
        Sql,
        "select dblink('dbname=a password=<S> host=b', 'select 1');",
    ),
    (Redis, "AUTH <S>"),
    (Redis, "auth default <S>"),
    (Redis, "CONFIG SET requirepass \"<S>\""),
    (Redis, "ACL SETUSER bob on ><S> ~* +@all"),
    (Code, "password = \"<S>\""),
    (Code, "os.environ['API_TOKEN'] = '<S>'"),
    (Code, "client = Client(host, api_key='<S>')"),
    (Code, "fetch(url, {headers: {Authorization: 'Bearer <S>'}})"),
    (Code, "const c = {token: '<S>'}"),
];

/// Commands without a secret that is certain.
const HARMLESS: &[(Language, &str)] = &[
    (Shell, "git commit -m 'fix password=handling in login form'"),
    (
        Shell,
        "git commit -m \"Add token: refresh and secret: rotation\"",
    ),
    (Shell, "grep -r password= src/"),
    (Shell, "grep -rn 'api_key' ."),
    (Shell, "mysql -uroot -p shop"),
    (Shell, "mysql -p$PW shop"),
    (Shell, "mysql -p\"$DB_PASSWORD\" shop"),
    (Shell, "mysql -p\"$(pass show db)\" shop"),
    (Shell, "export TOKEN=$(gh auth token)"),
    (Shell, "export TOKEN=`cat /run/token`"),
    (Shell, "PGPASSWORD=${DB_PASSWORD} psql"),
    (Shell, "curl -u $USER:$PASS https://corp.io"),
    (Shell, "curl -u bob https://corp.io"),
    (
        Shell,
        "curl -H \"Authorization: Bearer $TOKEN\" https://corp.io",
    ),
    (
        Shell,
        "curl -H 'Authorization: Bearer <token>' https://corp.io",
    ),
    (Shell, "curl https://corp.io:8080/path/@scope/pkg"),
    (Shell, "docker run -p 8080:80 nginx"),
    (Shell, "docker login --password-stdin < token.txt"),
    (Shell, "git clone git@github.com:umpty/histsecret.git"),
    (Shell, "ssh -i ~/.ssh/id_ed25519 root@10.0.0.4"),
    (
        Shell,
        "git checkout 4f2a9c1e8b7d6a5f4e3d2c1b0a99887766554433",
    ),
    (
        Shell,
        "sha256sum -c 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
    ),
    (Shell, "kill -9 12345"),
    (Shell, "export PASSWORD_FILE=/run/secrets/db"),
    (Shell, "./tool --token-type bearer --max-tokens 4096"),
    (Shell, "./tool --password-file ./secret1.txt"),
    (Shell, "export SSH_KEY=~/.ssh/id_rsa2"),
    (Shell, "export API_KEY=your_api_key_123"),
    (Shell, "export API_KEY=xxxxxxxxxxxxxxxx"),
    (Shell, "docker run -e POSTGRES_PASSWORD=postgres postgres"),
    (
        Shell,
        "kubectl get secret db -o jsonpath='{.data.password}' | base64 -d",
    ),
    (
        Shell,
        "kubectl create secret generic db --from-file=key.json",
    ),
    (Shell, "kubectl delete secret db"),
    (Shell, "openssl rand -base64 32"),
    (Shell, "openssl passwd -6"),
    (Shell, "vault login"),
    (Shell, "python3.11 -m venv .venv"),
    (Shell, "ls -la"),
    (Shell, "npm run build:prod2"),
    (
        Shell,
        concat!(
            "aws iam delete-access-key --access-key-id AKI",
            "AQ3EGR5TYNB7KLMZA"
        ),
    ),
    (Shell, "ssh-keygen -t ed25519 -N ''"),
    (Shell, "gh secret set DEPLOY_KEY < key.pem"),
    (Shell, "terraform apply -var 'token_ttl=3600'"),
    (Shell, "chmod 600 ~/.pgpass && cat token.json"),
    (Shell, "docker run -d --name mysql -p3306:3306 mysql:8"),
    (Shell, "docker run -d --name mariadb -p3306:3306 mariadb"),
    (Shell, "docker run -d --name mongo -p27017:27017 mongo:7"),
    (
        Shell,
        "docker run --name mysql -p 127.0.0.1:3306:3306 -d mysql:8",
    ),
    (Shell, "podman run -d --name mysql -p3306:3306 mysql:8"),
    (Shell, "docker-compose run --name mysql -p3306:3306 mysql"),
    (Shell, "docker compose run --rm -p3306:3306 mysql"),
    (Shell, "docker run mysql:8 -p3307"),
    (Shell, "mkpasswd -m sha-512"),
    (Shell, "mkpasswd --method=sha-512 --rounds 5000"),
    (Shell, "az webapp up -n site -p MyPlan1"),
    (
        Shell,
        "az functionapp create -g rg1 -n app1 -p Plan2 -s store3",
    ),
    (
        Shell,
        "helm install app chart --set auth.existingSecret=app-db2",
    ),
    (
        Shell,
        "helm upgrade app chart --set ingress.tls.secret=app-tls2",
    ),
    (
        Shell,
        "helm install app chart --set imagePullSecrets[0].name=reg2",
    ),
    (
        Shell,
        "kubectl create secret docker-registry reg2 --docker-server=ghcr.io",
    ),
    (
        Shell,
        "kubectl create secret tls app-tls2 --cert=a.crt --key=a.key",
    ),
    (
        Shell,
        "aws secretsmanager get-secret-value --secret-id prod/db1",
    ),
    (
        Shell,
        "gcloud secrets versions access latest --secret=db-password2",
    ),
    (
        Shell,
        "gcloud run deploy app --set-secrets=DB_PASSWORD=db-password2:latest",
    ),
    (Shell, "curl -b cookies.txt -c cookies.txt https://corp.io"),
    (Shell, "curl -b lang=nl https://corp.io"),
    (Shell, "snmpwalk -v2c -c public 10.0.0.1"),
    (Shell, "aws apigateway get-api-key --api-key a1b2c3d4e5"),
    (
        Shell,
        "aws rds-data x --secret-arn \"arn:aws:secretsmanager:us-west-2:123456789012:secret:Db1-a1b2c3\"",
    ),
    (
        Shell,
        "aws cognito-idp x --token-validity-units AccessToken=hours,IdToken=days,RefreshToken=days",
    ),
    (Shell, "docker build --secret id=npm1,src=$HOME/.npmrc ."),
    (
        Shell,
        "docker service create --name web --secret site2.key nginx",
    ),
    (
        Shell,
        "kubectl get secret app-tls2 -o jsonpath='{.items[?(@.type==\"x\")].data.a1}'",
    ),
    (
        Shell,
        "kubectl get secret --all-namespaces -l \"owner=helm3\"",
    ),
    (
        Shell,
        "kubectl create secret generic a --from-literal=username='devuser'",
    ),
    (
        Shell,
        "gcloud secrets create db-password2 --replication-policy=automatic",
    ),
    (
        Shell,
        "terraform import aws_secretsmanager_secret.db1 arn:aws:secretsmanager:us-west-2:12:secret:db1-Ab12",
    ),
    (
        Shell,
        "terraform plan -var 'token_ttl=1h' -var-file=prod2.tfvars",
    ),
    (Shell, "az keyvault secret show --name db2 --vault-name kv1"),
    (Shell, "az storage account keys list -n store1 -g rg2"),
    (Shell, "passwd bob"),
    (Shell, "export NOMAD_TOKEN=\"<first token2 to use>\""),
    (Shell, "TOKEN=GitHub"),
    (Shell, "curl https://token:TOKEN@corp.io/a@b1"),
    (
        Shell,
        "ldapsearch -b 'DC=corp1-with-a-long-name-2,DC=io' -w '' uid=a",
    ),
    (
        Shell,
        "grep -r -- '-----BEGIN RSA PRIVATE KEY----- and more of it' .",
    ),
    (Shell, "openssl enc -aes256 -k <KEY> -d -in a.enc"),
    (
        Shell,
        "az storage blob list --connection-string 'Endpoint=https://a.io;Id=x;Secret=xxx'",
    ),
    (
        Shell,
        "az storage blob list --account-name a1 --account-key 0000-0000",
    ),
    (
        Shell,
        "docker exec db bash -c 'mysqladmin --password=\"$(cat /run/secrets/pw1)\" ping'",
    ),
    (Shell, "ibmcloud login --apikey @path/to/key1.json"),
    (Shell, "patator ssh_login user=FILE0 password=FILE1"),
    (Shell, "psexec.py -hashes LM_Hash:NT_Hash corp/ada@h1"),
    (Shell, "systemd-cryptenroll --password path/to/luks2_disk"),
    (
        Shell,
        "kubeadm join a:1 --token <token> <host>:<port> --discovery-token-ca-cert-hash sha256:<hash>",
    ),
    (Shell, "ls | passwd bob"),
    (Shell, "git commit -m 'Rotate the token: see SEC-12b'"),
    (Shell, "token: refresh"),
    (Fish, "set -x API_TOKEN (pass show api)"),
    (Fish, "set -x API_TOKEN $OTHER"),
    (PowerShell, "$env:API_TOKEN = Get-Secret"),
    (Sql, "SELECT password, token FROM users WHERE id = '7';"),
    (Sql, "SELECT * FROM users WHERE password IS NULL;"),
    (Sql, "select * from users where password = 'x1y2z3';"),
    (Sql, "delete from sessions where key='abc1x2';"),
    (PowerShell, "Select-String 'password=abc1x' f1"),
    (Fish, "string match -r 'token=abc1x' $x"),
    (Sql, "ALTER USER app WITH PASSWORD NULL;"),
    (Sql, "CREATE TABLE t (id int PRIMARY KEY, secret text);"),
    (Sql, "SELECT 1 FROM u WHERE password = $1 AND user = $2;"),
    (Sql, "SET password_encryption = 'scram-sha-256';"),
    (
        Sql,
        "SELECT json_object(KEY 'a1' VALUE 2), x['key'], 'b2c';",
    ),
    (Code, "headers.delete('authorization', headers.H2)"),
    (Redis, "GET session:token:77"),
    (Redis, "SET user:1:password_changed yes"),
    (Code, "password = getpass.getpass()"),
    (Code, "token = os.environ['TOKEN']"),
    (Code, "def login(user, password: str = None):"),
    (Code, "tokens = text.split(' ')"),
    (Code, "x = d['password']"),
];

/// Not a value that could be real, and different in every place.
fn secret(seed: usize) -> String {
    let letters = b"kQ7vR2mWx9Lp4ZtB8nHc3Jd6Fs5Gy";
    (0..18)
        .map(|at| char::from(letters[(seed * 7 + at * at + at * 3) % letters.len()]))
        .collect()
}

#[test]
fn finds_all_of_every_secret() {
    for (number, (language, command)) in SECRETS.iter().enumerate() {
        let secret = secret(number);
        let text = command.replace("<S>", &secret);
        let found = secrets(text.as_bytes(), *language);
        let at = find(text.as_bytes(), secret.as_bytes()).unwrap();
        assert!(
            found.iter().any(|found| found.is_certain
                && found.place.start <= at
                && found.place.end >= at + secret.len()),
            "{command}: {found:?}"
        );
        let has_secret = |found: &Found| {
            find(&text.as_bytes()[found.place.clone()], secret.as_bytes()).is_some()
        };
        assert!(found.iter().all(has_secret), "{command}: {found:?}");
    }
}

#[test]
fn a_variable_of_a_program_always_has_a_password() {
    for (text, is_certain) in [
        ("PGPASSWORD=kestrel psql", true),
        ("PGPASSWORD=postgres psql", false),
        ("PASSWORD=kestrel psql", false),
    ] {
        let found = secrets(text.as_bytes(), Shell);
        assert_eq!(
            found.iter().any(|found| found.is_certain),
            is_certain,
            "{text}"
        );
    }
}

/// A program that is not known can start the one in its arguments, or only name
/// it.
#[test]
fn a_program_after_an_unknown_one_is_possible() {
    let found = secrets(b"runner mysql -uroot -pTr0ub4dor", Shell);
    assert_eq!(found.len(), 1);
    assert!(!found[0].is_certain);
    assert_eq!(secrets(b"brew install mysql -p", Shell), []);
}

/// Commands that people type every day, with names and values that look a little
/// like a secret.
#[test]
fn is_never_certain_about_ordinary_commands() {
    for command in include_str!("../../tests/ordinary.txt").lines() {
        let found = secrets(command.as_bytes(), Shell);
        assert!(
            !found.iter().any(|found| found.is_certain),
            "{command}: {found:?}"
        );
    }
}

#[test]
fn covers_what_printf_puts_into_a_format() {
    let text = b"printf 'password=%s\\n' 'Tr0ub4dor' > f";
    let found = secrets(text, Shell);
    assert_eq!(found.len(), 1);
    assert_eq!(&text[found[0].place.clone()], b"Tr0ub4dor");
}

#[test]
fn leaves_harmless_commands_alone() {
    for (language, command) in HARMLESS {
        let found = secrets(command.as_bytes(), *language);
        assert!(
            !found.iter().any(|found| found.is_certain),
            "{command}: {found:?}"
        );
    }
}

/// A password with spaces in a place that does not end it with a quote. All of it
/// has to go, also when only a part of it looks like a password.
#[test]
fn takes_a_password_with_spaces_whole() {
    for (text, expected) in [
        (
            "echo \"wifi password: Tr0ub4 kestrel osprey\" >> notes",
            "echo \"wifi password: ********\" >> notes",
        ),
        (
            "curl -d \"user=ada&password=Tr0ub4 kestrel osprey\" https://corp.io",
            "curl -d \"user=ada&password=********\" https://corp.io",
        ),
        (
            "ssh h 'echo \"passphrase = kestrel osprey tundra\" >> n'",
            "ssh h 'echo \"passphrase = ********\" >> n'",
        ),
        (
            "ssh h 'PASSWORD=Tr0ub4dor ./deploy --now'",
            "ssh h 'PASSWORD=******** ./deploy --now'",
        ),
        (
            "echo \"password: Tr0ub4's kestrel\"",
            "echo \"password: ********\"",
        ),
        (
            "echo \"Authorization: Bearer Tr0ub4 kestrel\"",
            "echo \"Authorization: Bearer ********\"",
        ),
        (
            "psql 'postgresql://app:Tr0ub4 kes/trel@db/app'",
            "psql 'postgresql://app:********@db/app'",
        ),
        ("password: Tr0ub4 kestrel osprey", "password: ********"),
        (
            "export A=1; echo 'token: Tr0ub4 kestrel\nkestrel'",
            "export A=1; echo 'token: ******** ...",
        ),
    ] {
        let found = secrets(text.as_bytes(), Shell);
        assert_eq!(crate::mask::masked(text.as_bytes(), &found), expected);
    }
}

#[test]
fn a_password_typed_as_a_command_is_possible() {
    let found = secrets(b"  Tr0ub4dor&3 ", Shell);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].place.clone(), found[0].is_certain),
        (2..13, false)
    );
}

mod any_text {
    use proptest::prelude::*;

    use super::*;
    use crate::mask::masked;

    const LANGUAGES: [Language; 7] = [Shell, Fish, PowerShell, Sql, Redis, Code, Language::Search];

    /// Pieces that lead to every part of the search.
    const PIECES: [&str; 48] = [
        "password",
        "=",
        "==",
        ":",
        " ",
        " ",
        "'",
        "\"",
        "\\",
        "$",
        "${",
        "}",
        "$(",
        ")",
        "`",
        "|",
        "<<<",
        "<<E\n",
        "\nE\n",
        "\n",
        "#",
        "&",
        ";",
        "<",
        ">",
        "mysql -p",
        "curl -u ",
        "a:b",
        "https://",
        "@",
        "/",
        "--token",
        "-----BEGIN PRIVATE KEY-----",
        "-----END ",
        "echo ",
        "sudo -S",
        "set -x ",
        "$env:A",
        "Authorization: Bearer ",
        "identified by '",
        "auth ",
        "eyJ",
        "ghp_",
        "x",
        "Ab3$",
        "\u{e9}",
        "config set ",
        "secret create --from-literal=",
    ];

    proptest! {
        #![proptest_config(ProptestConfig { cases: 4000, ..ProptestConfig::default() })]

        #[test]
        fn never_breaks_the_search(
            pieces in prop::collection::vec(prop::sample::select(&PIECES[..]), 0..24),
            bytes in prop::collection::vec(any::<u8>(), 0..12),
            language in prop::sample::select(&LANGUAGES[..]),
        ) {
            let mut text = pieces.concat().into_bytes();
            text.extend_from_slice(&bytes);
            text.extend_from_slice(pieces.concat().as_bytes());
            let found = secrets(&text, language);
            let mut end = 0;
            for found in &found {
                prop_assert!(found.place.start >= end && found.place.end > found.place.start);
                end = found.place.end;
            }
            prop_assert!(end <= text.len());
            let shown = masked(&text, &found);
            prop_assert!(!shown.contains(char::is_control));
        }
    }
}
