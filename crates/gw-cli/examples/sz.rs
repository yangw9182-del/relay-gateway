fn main(){
    println!("Group   {}", std::mem::size_of::<gw_core::config::Group>());
    println!("Account {}", std::mem::size_of::<gw_core::config::Account>());
    println!("Gateway {}", std::mem::size_of::<gw_core::config::GatewayConfig>());
    println!("Value   {}", std::mem::size_of::<serde_json::Value>());
    println!("Option<String> {}", std::mem::size_of::<Option<String>>());
    println!("HashSet<String> {}", std::mem::size_of::<std::collections::HashSet<String>>());
    println!("GroupView {}", std::mem::size_of::<gw_runtime::registry::GroupView>());
}
