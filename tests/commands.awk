# Prints the commands in documents, one on each line. A line that ends with a
# backslash goes on in the next one.
{
  line = $0
  sub(/^[ \t]*(text:[ \t]*)?(\$[ \t]+)?/, "", line)
  if (held != "") { line = held line; held = "" }
  else if (line !~ /^(sudo +)?(aws|az|docker|docker-compose|podman|kubectl|helm|gcloud|terraform|kubeadm|minikube|curl|export|echo) /) next
  if (line ~ /\\$/) { held = substr(line, 1, length(line) - 1); next }
  if (length(line) < 4000) print line
}
