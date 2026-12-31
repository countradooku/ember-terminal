# Bash reads either profiles or an --rcfile. Do what a login shell would.
if [[ -r /etc/profile ]]; then source /etc/profile; fi
for _hioke_file in ~/.bash_profile ~/.bash_login ~/.profile; do
  if [[ -r $_hioke_file ]]; then source "$_hioke_file"; break; fi
done
unset _hioke_file
