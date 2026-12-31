# Bash reads either profiles or an --rcfile. Do what a login shell would.
if [[ -r /etc/profile ]]; then source /etc/profile; fi
for _ember_file in ~/.bash_profile ~/.bash_login ~/.profile; do
  if [[ -r $_ember_file ]]; then source "$_ember_file"; break; fi
done
unset _ember_file
