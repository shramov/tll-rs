use tll::channel::*;

use tll::channel::base::*;
use tll::config::Config;
use tll::Result;

fn callback(c: &Channel, m: &Message) -> i32 {
    println!("Callback: {} {:?} {:?}", c.name(), m.type_, m.msgid);
    0
}

#[derive(Debug, Default)]
struct Echo {
    base: Base,
}

impl Extension for Echo {
    type Inner = Base;

    fn inner(&self) -> &Self::Inner {
        &self.base
    }
    fn inner_mut(&mut self) -> &mut Self::Inner {
        &mut self.base
    }
}

impl ChannelImpl for Echo {
    fn channel_protocol() -> &'static str {
        "echo"
    }
    fn open_policy() -> OpenPolicy {
        OpenPolicy::Manual
    }

    fn init(&mut self, url: &Config, master: Option<Channel>, context: &Context) -> Result<()> {
        println!("Create channel, master {:?}", master);
        self.logger().info(&format!("Create channel, master {:?}", master));
        self.inner_mut().init(url, master, context)
    }

    fn open(&mut self, url: &Config) -> Result<()> {
        println!("Open channel");
        self.inner_mut().open(url)
    }

    fn process(&mut self) -> Result<i32> {
        println!("Called process");
        if self.state() == State::Opening {
            self.set_state(State::Active);
        }
        Ok(0)
    }

    fn post(&mut self, msg: &Message) -> Result<()> {
        self.base_mut().callback(msg);
        Ok(())
    }
}

//#[test]
tll::declare_channel_impl!(Echo);

#[test]
fn test() -> Result<()> {
    let ctx = Context::new();
    assert!(ctx.channel("echo://;name=custom").is_err());
    ctx.register(Echo::channel_impl())?;

    {
        let mut r = ctx.channel("echo://host;name=custom;echo.scheme=yamls://[{name: Data, id: 10}]");
        assert!(r.is_ok());
        println!("Created channel");
        let c = r.as_mut()?.get_mut();

        assert_eq!(c.scheme(), None);

        assert!(c.callback_add(&callback, MsgMask::All).is_ok());

        assert_eq!(c.name(), "custom");
        assert_eq!(c.state(), State::Closed);

        assert!(c.open(None).is_ok());
        assert_eq!(c.state(), State::Opening);

        assert_eq!(c.process(), Ok(0));
        assert_eq!(c.state(), State::Active);

        let scheme = c.scheme();

        assert!(scheme.is_some());

        let names: Vec<&str> = scheme.as_ref().unwrap().messages().map(|x| x.name()).collect();
        assert_eq!(names, ["Data"]);

        assert!(c.post(Message::new().set_msgid(100).set_seq(100).set_data(b"abcd")).is_ok())
    }

    Ok(())
}

#[derive(Default, Debug)]
struct Counter {
    pub data: usize,
}

impl CallbackMut<()> for Counter {
    fn message_callback_mut(&mut self, _c: &Channel, m: &Message) -> i32 {
        println!("Callback {}: {:?}", self.data, m.get_type());
        self.data += 1;
        0
    }
}


#[test]
fn test_callback_del() -> Result<()> {
    let ctx = Context::new();
    ctx.register(Echo::channel_impl())?;

    let mut c = ctx.channel("echo://;name=echo;dump=frame")?;

    let mut d0 = Counter::default();
    let mut d1 = Counter::default();
    let mut c0 = Counter::default();
    let mut c1 = Counter::default();
    let cbd = c.callback_add_mut(&mut d0, MsgMask::Data)?;
    c.callback_add_mut(&mut d1, MsgMask::Data)?.release();
    let cbc = c.callback_add_mut(&mut c0, MsgMask::Control)?;
    c.callback_add_mut(&mut c1, MsgMask::Control)?.release();

    assert_eq!(c.state(), State::Closed);
    c.open(None)?;
    assert_eq!(c.state(), State::Opening);
    c.process()?;
    assert_eq!(c.state(), State::Active);

    let mut msg = Message::new();
    c.post(&msg)?;
    assert_eq!(d0.data, 1);
    assert_eq!(d1.data, 1);
    drop(cbd);
    c.post(&msg)?;
    assert_eq!(d0.data, 1);
    assert_eq!(d1.data, 2);

    msg.set_type(MsgType::Control);
    c.post(&msg)?;
    assert_eq!(c0.data, 1);
    assert_eq!(c1.data, 1);
    drop(cbc);
    c.post(&msg)?;
    assert_eq!(c0.data, 1);
    assert_eq!(c1.data, 2);

    Ok(())
}
