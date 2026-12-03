// Copyright 2014-2021 The winit contributors
// Copyright 2021-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0

use std::{
  cell::Cell,
  collections::HashMap,
  ffi::{c_char, CStr, CString},
};

use objc2::runtime::{
  AnyClass as Class, AnyObject as Object, AnyProtocol as Protocol, ClassBuilder as ClassDecl, Sel,
};

use crate::{
  dpi::PhysicalPosition,
  event::{DeviceId as RootDeviceId, Event, Force, Touch, TouchPhase, WindowEvent},
  platform::ios::MonitorHandleExtIOS,
  platform_impl::platform::{
    app_state::{self, OSCapabilities},
    event_loop::{self, EventProxy, EventWrapper},
    ffi::{
      id, nil, CGFloat, CGPoint, CGRect, UIForceTouchCapability, UIInterfaceOrientationMask,
      UIRectEdge, UITouchPhase, UITouchType, BOOL, NO, YES,
    },
    window::PlatformSpecificWindowBuilderAttributes,
    DeviceId,
  },
  window::{Fullscreen, WindowAttributes, WindowId as RootWindowId},
};

macro_rules! add_property {
    (
        $decl:ident,
        $name:ident: $t:ty,
        $setter_name:ident: |$object:ident| $after_set:expr,
        $getter_name:ident,
    ) => {
        add_property!(
            $decl,
            $name: $t,
            $setter_name: true, |_, _|{}; |$object| $after_set,
            $getter_name,
        )
    };
    (
        $decl:ident,
        $name:ident: $t:ty,
        $setter_name:ident: $capability:expr, $err:expr; |$object:ident| $after_set:expr,
        $getter_name:ident,
    ) => {
        {
            const VAR_NAME: &'static str = concat!("_", stringify!($name));
            $decl.add_ivar::<$t>(&CString::new(VAR_NAME).unwrap());
            let setter = if $capability {
                #[allow(non_snake_case)]
                extern "C" fn $setter_name($object: &mut Object, _: Sel, value: $t) {
                    #[allow(deprecated)] // TODO: define_class!
                    unsafe {
                        *$object.get_mut_ivar::<$t>(VAR_NAME) = value;
                    }
                    $after_set
                }
                $setter_name
            } else {
                #[allow(non_snake_case)]
                extern "C" fn $setter_name($object: &mut Object, _: Sel, value: $t) {
                    #[allow(deprecated)] // TODO: define_class!
                    unsafe {
                        *$object.get_mut_ivar::<$t>(VAR_NAME) = value;
                    }
                    $err(&app_state::os_capabilities(), "ignoring")
                }
                $setter_name
            };
            #[allow(non_snake_case)]
            extern "C" fn $getter_name($object: &Object, _: Sel) -> $t {
                #[allow(deprecated)] // TODO: define_class!
                unsafe { *$object.get_ivar::<$t>(VAR_NAME) }
            }
            $decl.add_method(
                sel!($setter_name:),
                setter as extern "C" fn(_, _, _),
            );
            $decl.add_method(
                sel!($getter_name),
                $getter_name as extern "C" fn(_, _) -> _,
            );
        }
    };
}

// requires main thread
unsafe fn get_view_class(root_view_class: &'static Class) -> &'static Class {
  assert_main_thread!("Tao view classes can only be registered on the main thread");
  thread_local! {
    static CLASSES: super::process_lifetime::ProcessLifetime<HashMap<*const Class, &'static Class>> =
      const { super::process_lifetime::ProcessLifetime::new() };
    static NEXT_ID: Cell<usize> = const { Cell::new(0) };
  }
  let cache = CLASSES.with(|classes| classes.get_or_init(HashMap::new));
  let mut classes = cache.borrow_mut();
  *classes.entry(root_view_class).or_insert_with(move || {
    let uiview_class = class!(UIView);
    let is_uiview: bool = msg_send![root_view_class, isSubclassOfClass: uiview_class];
    assert!(is_uiview, "`root_view_class` must inherit from `UIView`");

    extern "C" fn draw_rect(object: &Object, _: Sel, rect: CGRect) {
      unsafe {
        let window: id = msg_send![object, window];
        assert!(!window.is_null());
        app_state::handle_nonuser_events(
          std::iter::once(EventWrapper::StaticEvent(Event::RedrawRequested(
            RootWindowId(window.into()),
          )))
          .chain(std::iter::once(EventWrapper::StaticEvent(
            Event::RedrawEventsCleared,
          ))),
        );
        let superclass: &'static Class = msg_send![object, superclass];
        let () = msg_send![super(object, superclass), drawRect: rect];
      }
    }

    extern "C" fn layout_subviews(object: &Object, _: Sel) {
      unsafe {
        let superclass: &'static Class = msg_send![object, superclass];
        let () = msg_send![super(object, superclass), layoutSubviews];

        let window: id = msg_send![object, window];
        assert!(!window.is_null());
        let window_bounds: CGRect = msg_send![window, bounds];
        let screen: id = msg_send![window, screen];
        let screen_space: id = msg_send![screen, coordinateSpace];
        let screen_frame: CGRect =
          msg_send![object, convertRect:window_bounds, toCoordinateSpace:screen_space];
        let scale_factor: CGFloat = msg_send![screen, scale];
        let size = crate::dpi::LogicalSize {
          width: screen_frame.size.width as f64,
          height: screen_frame.size.height as f64,
        }
        .to_physical(scale_factor.into());

        // If the app is started in landscape, the view frame and window bounds can be mismatched.
        // The view frame will be in portrait and the window bounds in landscape. So apply the
        // window bounds to the view frame to make it consistent.
        let view_frame: CGRect = msg_send![object, frame];
        if view_frame != window_bounds {
          let () = msg_send![object, setFrame: window_bounds];
        }

        app_state::handle_nonuser_event(EventWrapper::StaticEvent(Event::WindowEvent {
          window_id: RootWindowId(window.into()),
          event: WindowEvent::Resized(size),
        }));
      }
    }

    extern "C" fn set_content_scale_factor(
      object: &Object,
      _: Sel,
      untrusted_scale_factor: CGFloat,
    ) {
      unsafe {
        let superclass: &'static Class = msg_send![object, superclass];
        let () = msg_send![
          super(object, superclass),
          setContentScaleFactor: untrusted_scale_factor
        ];

        let window: id = msg_send![object, window];
        // `window` is null when `setContentScaleFactor` is invoked prior to `[UIWindow
        // makeKeyAndVisible]` at window creation time (either manually or internally by
        // UIKit when the `UIView` is first created), in which case we send no events here
        if window.is_null() {
          return;
        }
        // `setContentScaleFactor` may be called with a value of 0, which means "reset the
        // content scale factor to a device-specific default value", so we can't use the
        // parameter here. We can query the actual factor using the getter
        let scale_factor: CGFloat = msg_send![object, contentScaleFactor];
        assert!(
          !scale_factor.is_nan()
            && scale_factor.is_finite()
            && scale_factor.is_sign_positive()
            && scale_factor > 0.0,
          "invalid scale_factor set on UIView",
        );
        let scale_factor: f64 = scale_factor.into();
        let bounds: CGRect = msg_send![object, bounds];
        let screen: id = msg_send![window, screen];
        let screen_space: id = msg_send![screen, coordinateSpace];
        let screen_frame: CGRect =
          msg_send![object, convertRect:bounds, toCoordinateSpace:screen_space];
        let size = crate::dpi::LogicalSize {
          width: screen_frame.size.width as _,
          height: screen_frame.size.height as _,
        };
        app_state::handle_nonuser_events(
          std::iter::once(EventWrapper::EventProxy(EventProxy::DpiChangedProxy {
            window_id: window,
            scale_factor,
            suggested_size: size,
          }))
          .chain(std::iter::once(EventWrapper::StaticEvent(
            Event::WindowEvent {
              window_id: RootWindowId(window.into()),
              event: WindowEvent::Resized(size.to_physical(scale_factor)),
            },
          ))),
        );
      }
    }

    extern "C" fn handle_touches(object: &Object, _: Sel, touches: id, _: id) {
      unsafe {
        let window: id = msg_send![object, window];
        assert!(!window.is_null());
        let uiscreen: id = msg_send![window, screen];
        let touches_enum: id = msg_send![touches, objectEnumerator];
        let mut touch_events = Vec::new();
        let os_supports_force = app_state::os_capabilities().force_touch;
        loop {
          let touch: id = msg_send![touches_enum, nextObject];
          if touch == nil {
            break;
          }
          let logical_location: CGPoint = msg_send![touch, locationInView: nil];
          let touch_type: UITouchType = msg_send![touch, type];
          let force = if os_supports_force {
            let trait_collection: id = msg_send![object, traitCollection];
            let touch_capability: UIForceTouchCapability =
              msg_send![trait_collection, forceTouchCapability];
            // Both the OS _and_ the device need to be checked for force touch support.
            if touch_capability == UIForceTouchCapability::Available {
              let force: CGFloat = msg_send![touch, force];
              let max_possible_force: CGFloat = msg_send![touch, maximumPossibleForce];
              let altitude_angle: Option<f64> = if touch_type == UITouchType::Pencil {
                let angle: CGFloat = msg_send![touch, altitudeAngle];
                Some(angle as _)
              } else {
                None
              };
              Some(Force::Calibrated {
                force: force as _,
                max_possible_force: max_possible_force as _,
                altitude_angle,
              })
            } else {
              None
            }
          } else {
            None
          };
          let touch_id = touch as u64;
          let phase: UITouchPhase = msg_send![touch, phase];
          let phase = match phase {
            UITouchPhase::Began => TouchPhase::Started,
            UITouchPhase::Moved => TouchPhase::Moved,
            // 2 is UITouchPhase::Stationary and is not expected here
            UITouchPhase::Ended => TouchPhase::Ended,
            UITouchPhase::Cancelled => TouchPhase::Cancelled,
            _ => panic!("unexpected touch phase: {:?}", phase as i32),
          };

          let physical_location = {
            let scale_factor: CGFloat = msg_send![object, contentScaleFactor];
            PhysicalPosition::from_logical::<(f64, f64), f64>(
              (logical_location.x as _, logical_location.y as _),
              scale_factor,
            )
          };
          touch_events.push(EventWrapper::StaticEvent(Event::WindowEvent {
            window_id: RootWindowId(window.into()),
            event: WindowEvent::Touch(Touch {
              device_id: RootDeviceId(DeviceId { uiscreen }),
              id: touch_id,
              location: physical_location,
              force,
              phase,
            }),
          }));
        }
        app_state::handle_nonuser_events(touch_events);
      }
    }

    let id = NEXT_ID.with(|counter| {
      let id = counter.get();
      counter.set(id.checked_add(1).expect("Tao UIView class IDs exhausted"));
      id
    });
    let mut decl = ClassDecl::new(
      &CString::new(format!("TaoUIView{id}")).unwrap(),
      root_view_class,
    )
    .expect("Failed to declare class `TaoUIView`");
    decl.add_method(sel!(drawRect:), draw_rect as extern "C" fn(_, _, _));
    decl.add_method(sel!(layoutSubviews), layout_subviews as extern "C" fn(_, _));
    decl.add_method(
      sel!(setContentScaleFactor:),
      set_content_scale_factor as extern "C" fn(_, _, _),
    );

    decl.add_method(
      sel!(touchesBegan:withEvent:),
      handle_touches as extern "C" fn(_, _, _, _),
    );
    decl.add_method(
      sel!(touchesMoved:withEvent:),
      handle_touches as extern "C" fn(_, _, _, _),
    );
    decl.add_method(
      sel!(touchesEnded:withEvent:),
      handle_touches as extern "C" fn(_, _, _, _),
    );
    decl.add_method(
      sel!(touchesCancelled:withEvent:),
      handle_touches as extern "C" fn(_, _, _, _),
    );

    decl.register()
  })
}

// requires main thread
unsafe fn get_view_controller_class() -> &'static Class {
  assert_main_thread!("Tao UIKit classes can only be registered on the main thread");
  thread_local! {
    static CLASS: Cell<Option<&'static Class>> = const { Cell::new(None) };
  }
  if CLASS.with(Cell::get).is_none() {
    let os_capabilities = app_state::os_capabilities();

    let uiviewcontroller_class = class!(UIViewController);

    extern "C" fn should_autorotate(_: &Object, _: Sel) -> BOOL {
      YES
    }

    let mut decl = ClassDecl::new(
      CStr::from_bytes_with_nul(b"TaoUIViewController\0").unwrap(),
      uiviewcontroller_class,
    )
    .expect("Failed to declare class `TaoUIViewController`");
    decl.add_method(
      sel!(shouldAutorotate),
      should_autorotate as extern "C" fn(_, _) -> _,
    );
    add_property! {
        decl,
        prefers_status_bar_hidden: BOOL,
        setPrefersStatusBarHidden: |object| {
            unsafe {
                let () = msg_send![object, setNeedsStatusBarAppearanceUpdate];
            }
        },
        prefersStatusBarHidden,
    }
    add_property! {
        decl,
        prefers_home_indicator_auto_hidden: BOOL,
        setPrefersHomeIndicatorAutoHidden:
            os_capabilities.home_indicator_hidden,
            OSCapabilities::home_indicator_hidden_err_msg;
            |object| {
                unsafe {
                    let () = msg_send![object, setNeedsUpdateOfHomeIndicatorAutoHidden];
                }
            },
        prefersHomeIndicatorAutoHidden,
    }
    add_property! {
        decl,
        supported_orientations: UIInterfaceOrientationMask,
        setSupportedInterfaceOrientations: |object| {
            unsafe {
                let () = msg_send![class!(UIViewController), attemptRotationToDeviceOrientation];
            }
        },
        supportedInterfaceOrientations,
    }
    add_property! {
        decl,
        preferred_screen_edges_deferring_system_gestures: UIRectEdge,
        setPreferredScreenEdgesDeferringSystemGestures:
            os_capabilities.defer_system_gestures,
            OSCapabilities::defer_system_gestures_err_msg;
            |object| {
                unsafe {
                    let () = msg_send![object, setNeedsUpdateOfScreenEdgesDeferringSystemGestures];
                }
            },
        preferredScreenEdgesDeferringSystemGestures,
    }
    let class = decl.register();
    CLASS.with(|slot| slot.set(Some(class)));
  }
  CLASS.with(Cell::get).unwrap()
}

// requires main thread
unsafe fn get_window_class() -> &'static Class {
  assert_main_thread!("Tao UIKit classes can only be registered on the main thread");
  thread_local! {
    static CLASS: Cell<Option<&'static Class>> = const { Cell::new(None) };
  }
  if CLASS.with(Cell::get).is_none() {
    let uiwindow_class = class!(UIWindow);

    extern "C" fn become_key_window(object: &Object, _: Sel) {
      unsafe {
        app_state::handle_nonuser_event(EventWrapper::StaticEvent(Event::WindowEvent {
          window_id: RootWindowId(object.into()),
          event: WindowEvent::Focused(true),
        }));
        let () = msg_send![super(object, class!(UIWindow)), becomeKeyWindow];
      }
    }

    extern "C" fn resign_key_window(object: &Object, _: Sel) {
      unsafe {
        app_state::handle_nonuser_event(EventWrapper::StaticEvent(Event::WindowEvent {
          window_id: RootWindowId(object.into()),
          event: WindowEvent::Focused(false),
        }));
        let () = msg_send![super(object, class!(UIWindow)), resignKeyWindow];
      }
    }

    let mut decl = ClassDecl::new(
      CStr::from_bytes_with_nul(b"TaoUIWindow\0").unwrap(),
      uiwindow_class,
    )
    .expect("Failed to declare class `TaoUIWindow`");
    decl.add_method(
      sel!(becomeKeyWindow),
      become_key_window as extern "C" fn(_, _),
    );
    decl.add_method(
      sel!(resignKeyWindow),
      resign_key_window as extern "C" fn(_, _),
    );

    let class = decl.register();
    CLASS.with(|slot| slot.set(Some(class)));
  }
  CLASS.with(Cell::get).unwrap()
}

// requires main thread
pub unsafe fn create_view(
  _window_attributes: &WindowAttributes,
  platform_attributes: &PlatformSpecificWindowBuilderAttributes,
  frame: CGRect,
) -> id {
  let class = get_view_class(platform_attributes.root_view_class);

  let view: id = msg_send![class, alloc];
  assert!(!view.is_null(), "Failed to create `UIView` instance");
  let view: id = msg_send![view, initWithFrame: frame];
  assert!(!view.is_null(), "Failed to initialize `UIView` instance");
  let () = msg_send![view, setMultipleTouchEnabled: YES];
  if let Some(scale_factor) = platform_attributes.scale_factor {
    let () = msg_send![view, setContentScaleFactor: scale_factor as CGFloat];
  }

  view
}

// requires main thread
pub unsafe fn create_view_controller(
  _window_attributes: &WindowAttributes,
  platform_attributes: &PlatformSpecificWindowBuilderAttributes,
  view: id,
) -> id {
  let class = get_view_controller_class();

  let view_controller: id = msg_send![class, alloc];
  assert!(
    !view_controller.is_null(),
    "Failed to create `UIViewController` instance"
  );
  let view_controller: id = msg_send![view_controller, init];
  assert!(
    !view_controller.is_null(),
    "Failed to initialize `UIViewController` instance"
  );
  let status_bar_hidden = if platform_attributes.prefers_status_bar_hidden {
    YES
  } else {
    NO
  };
  let idiom = event_loop::get_idiom();
  let supported_orientations = UIInterfaceOrientationMask::from_valid_orientations_idiom(
    platform_attributes.valid_orientations,
    idiom,
  );
  let prefers_home_indicator_hidden = if platform_attributes.prefers_home_indicator_hidden {
    YES
  } else {
    NO
  };
  let edges: UIRectEdge = platform_attributes
    .preferred_screen_edges_deferring_system_gestures
    .into();
  let () = msg_send![
    view_controller,
    setPrefersStatusBarHidden: status_bar_hidden
  ];
  let () = msg_send![
    view_controller,
    setSupportedInterfaceOrientations: supported_orientations
  ];
  let () = msg_send![
    view_controller,
    setPrefersHomeIndicatorAutoHidden: prefers_home_indicator_hidden
  ];
  let () = msg_send![
    view_controller,
    setPreferredScreenEdgesDeferringSystemGestures: edges
  ];
  let () = msg_send![view_controller, setView: view];
  view_controller
}

// UIKit owns scene activation; Tao owns the windows and their Rust event loop.
// Keep one strong scene reference for this single-scene application. No UIKit
// object is accessed from a worker thread.
thread_local! {
  static WINDOW_SCENE: Cell<id> = const { Cell::new(nil) };
  static SCENE_LAUNCHED: Cell<bool> = const { Cell::new(false) };
}

pub unsafe fn attach_window_to_scene(window: id) -> bool {
  assert_main_thread!("Tao scenes can only be accessed on the main thread");
  WINDOW_SCENE.with(|current| {
    let scene = current.get();
    if scene == nil {
      return false;
    }
    let () = msg_send![window, setWindowScene: scene];
    true
  })
}

// requires main thread
pub unsafe fn create_window(
  window_attributes: &WindowAttributes,
  _platform_attributes: &PlatformSpecificWindowBuilderAttributes,
  frame: CGRect,
  view_controller: id,
) -> id {
  let class = get_window_class();

  let window: id = msg_send![class, alloc];
  assert!(!window.is_null(), "Failed to create `UIWindow` instance");
  let scene = WINDOW_SCENE.with(Cell::get);
  let window: id = if scene == nil {
    // Windows constructed before UIApplicationMain are attached when the first
    // UIWindowScene connects, before becoming visible.
    msg_send![window, initWithFrame: frame]
  } else {
    let window: id = msg_send![window, initWithWindowScene: scene];
    let () = msg_send![window, setFrame: frame];
    window
  };
  assert!(
    !window.is_null(),
    "Failed to initialize `UIWindow` instance"
  );
  let () = msg_send![window, setRootViewController: view_controller];
  if scene == nil {
    match window_attributes.fullscreen {
      Some(Fullscreen::Exclusive(ref video_mode)) => {
        let uiscreen = video_mode.monitor().ui_screen() as id;
        let () = msg_send![uiscreen, setCurrentMode: video_mode.video_mode.screen_mode.0];
        msg_send![window, setScreen:video_mode.monitor().ui_screen()]
      }
      Some(Fullscreen::Borderless(ref monitor)) => {
        let uiscreen: id = match &monitor {
          Some(monitor) => monitor.ui_screen() as id,
          None => {
            let uiscreen: id = msg_send![window, screen];
            uiscreen
          }
        };

        msg_send![window, setScreen: uiscreen]
      }
      None => (),
    }
  }

  window
}

pub fn create_delegate_class() {
  extern "C" fn did_finish_launching(_: &Object, _: Sel, _: id, _: id) -> BOOL {
    // Scene connection is the point at which a window can be created. Starting
    // Tao here would race UIWindowScene creation on modern iOS.
    YES
  }

  fn handle_deep_link(url: id) {
    unsafe {
      // GroundStation: a document opened in place (Files, iCloud Drive) is
      // readable only through the delivered URL's security scope, which a
      // path rebuilt from the `Opened` event cannot regain. Start it here and
      // keep it for the process (the app reads the file once, at once). A
      // copied Inbox file or an ordinary link returns NO, harmlessly.
      let is_file: bool = msg_send![url, isFileURL];
      if is_file {
        let _: bool = msg_send![url, startAccessingSecurityScopedResource];
      }
      let absolute_url: id = msg_send![url, absoluteString];
      let bytes = {
        let bytes: *const c_char = msg_send![absolute_url, UTF8String];
        bytes as *const u8
      };

      // 4 represents utf8 encoding
      let len = msg_send![absolute_url, lengthOfBytesUsingEncoding: 4];
      let bytes = std::slice::from_raw_parts(bytes, len);

      let url = url::Url::parse(std::str::from_utf8(bytes).unwrap()).unwrap();

      app_state::handle_nonuser_event(EventWrapper::StaticEvent(Event::Opened { urls: vec![url] }));
    }
  }

  // custom URL schemes
  // https://developer.apple.com/documentation/xcode/defining-a-custom-url-scheme-for-your-app
  extern "C" fn application_open_url(
    _self: &Object,
    _cmd: Sel,
    _app: id,
    url: id,
    _options: id,
  ) -> BOOL {
    handle_deep_link(url);

    YES
  }

  // universal links
  // https://developer.apple.com/documentation/xcode/supporting-universal-links-in-your-app
  extern "C" fn application_continue(
    _: &Object,
    _: Sel,
    _application: id,
    user_activity: id,
    _restoration_handler: id,
  ) -> BOOL {
    unsafe {
      let webpage_url: id = msg_send![user_activity, webpageURL];
      if webpage_url == nil {
        return NO;
      }

      handle_deep_link(webpage_url);

      YES
    }
  }

  extern "C" fn did_become_active(_: &Object, _: Sel, _: id) {
    unsafe { app_state::handle_nonuser_event(EventWrapper::StaticEvent(Event::Resumed)) }
  }

  extern "C" fn will_resign_active(_: &Object, _: Sel, _: id) {
    unsafe { app_state::handle_nonuser_event(EventWrapper::StaticEvent(Event::Suspended)) }
  }

  extern "C" fn will_enter_foreground(_: &Object, _: Sel, _: id) {}
  extern "C" fn did_enter_background(_: &Object, _: Sel, _: id) {}

  extern "C" fn will_terminate(_: &Object, _: Sel, _: id) {
    unsafe {
      let app: id = msg_send![class!(UIApplication), sharedApplication];
      let windows: id = msg_send![app, windows];
      let windows_enum: id = msg_send![windows, objectEnumerator];
      let mut events = Vec::new();
      loop {
        let window: id = msg_send![windows_enum, nextObject];
        if window == nil {
          break;
        }
        let is_tao_window: bool = msg_send![window, isKindOfClass: class!(TaoUIWindow)];
        if is_tao_window {
          events.push(EventWrapper::StaticEvent(Event::WindowEvent {
            window_id: RootWindowId(window.into()),
            event: WindowEvent::Destroyed,
          }));
        }
      }
      app_state::handle_nonuser_events(events);
      app_state::terminated();
    }
  }

  /// Calls `f` with each object of an `NSSet`/`NSArray`; a nil collection has none.
  ///
  /// A plain launch connects a scene with nil `URLContexts` (and `userActivities` can be
  /// nil). Messaging nil is a no-op in release builds but panics under objc2's debug
  /// checks, and a panic inside these `extern "C"` callbacks cannot unwind: it aborts.
  unsafe fn for_each_object(collection: id, mut f: impl FnMut(id)) {
    if collection == nil {
      return;
    }
    let enumerator: id = msg_send![collection, objectEnumerator];
    if enumerator == nil {
      return;
    }
    loop {
      let object: id = msg_send![enumerator, nextObject];
      if object == nil {
        break;
      }
      f(object);
    }
  }

  extern "C" fn scene_open_urls(_: &Object, _: Sel, _: id, contexts: id) {
    unsafe {
      for_each_object(contexts, |context| {
        let url: id = msg_send![context, URL];
        if url != nil {
          handle_deep_link(url);
        }
      });
    }
  }

  extern "C" fn scene_continue(_: &Object, _: Sel, _: id, activity: id) {
    unsafe {
      if activity == nil {
        return;
      }
      let url: id = msg_send![activity, webpageURL];
      if url != nil {
        handle_deep_link(url);
      }
    }
  }

  extern "C" fn scene_connect(delegate: &Object, _: Sel, scene: id, _: id, options: id) {
    unsafe {
      assert_main_thread!("Tao scene connection requires the main thread");
      let is_window_scene: bool = msg_send![scene, isKindOfClass: class!(UIWindowScene)];
      if !is_window_scene {
        return;
      }
      let _: id = msg_send![scene, retain];
      let previous = WINDOW_SCENE.with(|current| current.replace(scene));
      // A restored single scene reuses Tao's existing windows and event loop.
      if previous != nil {
        let windows: id = msg_send![previous, windows];
        let windows: id = if windows == nil {
          nil
        } else {
          msg_send![windows, copy]
        };
        for_each_object(windows, |window| {
          let is_tao: bool = msg_send![window, isKindOfClass: class!(TaoUIWindow)];
          if is_tao {
            attach_window_to_scene(window);
            let () = msg_send![window, makeKeyAndVisible];
          }
        });
        if windows != nil {
          let () = msg_send![windows, release];
        }
        let () = msg_send![previous, release];
      }
      if !SCENE_LAUNCHED.with(|launched| launched.replace(true)) {
        app_state::did_finish_launching();
      }
      if options == nil {
        return;
      }
      let contexts: id = msg_send![options, URLContexts];
      scene_open_urls(delegate, sel!(scene:openURLContexts:), scene, contexts);
      let activities: id = msg_send![options, userActivities];
      for_each_object(activities, |activity| {
        scene_continue(delegate, sel!(scene:continueUserActivity:), scene, activity);
      });
    }
  }

  let ui_responder = class!(UIResponder);
  let mut scene_decl = ClassDecl::new(
    CStr::from_bytes_with_nul(b"TaoSceneDelegate\0").unwrap(),
    ui_responder,
  )
  .expect("Failed to declare class `TaoSceneDelegate`");
  unsafe {
    scene_decl.add_protocol(
      Protocol::get(CStr::from_bytes_with_nul(b"UIWindowSceneDelegate\0").unwrap()).unwrap(),
    );
    scene_decl.add_method(
      sel!(scene:willConnectToSession:options:),
      scene_connect as extern "C" fn(_, _, _, _, _),
    );
    scene_decl.add_method(
      sel!(sceneDidBecomeActive:),
      did_become_active as extern "C" fn(_, _, _),
    );
    scene_decl.add_method(
      sel!(sceneWillResignActive:),
      will_resign_active as extern "C" fn(_, _, _),
    );
    scene_decl.add_method(
      sel!(sceneWillEnterForeground:),
      will_enter_foreground as extern "C" fn(_, _, _),
    );
    scene_decl.add_method(
      sel!(sceneDidEnterBackground:),
      did_enter_background as extern "C" fn(_, _, _),
    );
    scene_decl.add_method(
      sel!(scene:openURLContexts:),
      scene_open_urls as extern "C" fn(_, _, _, _),
    );
    scene_decl.add_method(
      sel!(scene:continueUserActivity:),
      scene_continue as extern "C" fn(_, _, _, _),
    );
    scene_decl.register();
  }
  let mut decl = ClassDecl::new(
    CStr::from_bytes_with_nul(b"AppDelegate\0").unwrap(),
    ui_responder,
  )
  .expect("Failed to declare class `AppDelegate`");

  unsafe {
    decl.add_method(
      sel!(application:didFinishLaunchingWithOptions:),
      did_finish_launching as extern "C" fn(_, _, _, _) -> _,
    );

    decl.add_method(
      sel!(application:openURL:options:),
      application_open_url as extern "C" fn(_, _, _, _, _) -> _,
    );

    decl.add_method(
      sel!(application:continueUserActivity:restorationHandler:),
      application_continue as extern "C" fn(_, _, _, _, _) -> _,
    );

    decl.add_method(
      sel!(applicationDidBecomeActive:),
      did_become_active as extern "C" fn(_, _, _),
    );
    decl.add_method(
      sel!(applicationWillResignActive:),
      will_resign_active as extern "C" fn(_, _, _),
    );
    decl.add_method(
      sel!(applicationWillEnterForeground:),
      will_enter_foreground as extern "C" fn(_, _, _),
    );
    decl.add_method(
      sel!(applicationDidEnterBackground:),
      did_enter_background as extern "C" fn(_, _, _),
    );

    decl.add_method(
      sel!(applicationWillTerminate:),
      will_terminate as extern "C" fn(_, _, _),
    );

    decl.register();
  }
}
