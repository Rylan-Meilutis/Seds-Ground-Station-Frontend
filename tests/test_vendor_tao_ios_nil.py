"""Vendored Tao iOS scene callbacks must not message a nil collection.

A plain launch connects the scene with nil URLContexts (userActivities can be
nil too). objc2's debug checks panic on messaging nil, and a panic inside an
extern "C" callback aborts the app, so debug builds crashed at launch.
"""
import re
import unittest
from pathlib import Path

VIEW = Path(__file__).parents[1] / 'vendor-tao/src/platform_impl/ios/view.rs'


def function(source, name):
    start = source.index(f'fn {name}(')
    body = source.index('{', start)
    depth = 0
    for i in range(body, len(source)):
        depth += {'{': 1, '}': -1}.get(source[i], 0)
        if depth == 0:
            return source[start:i + 1]
    raise AssertionError(f'{name} has no end')


class VendorTaoIosNilTests(unittest.TestCase):
    def setUp(self):
        self.source = VIEW.read_text()

    def test_collection_helper_returns_for_nil(self):
        helper = function(self.source, 'for_each_object')
        guard = helper.index('if collection == nil')
        self.assertLess(guard, helper.index('objectEnumerator'))
        self.assertLess(helper.index('if enumerator == nil'), helper.index('nextObject'))

    def test_scene_callbacks_never_enumerate_directly(self):
        for name in ('scene_open_urls', 'scene_connect', 'scene_continue'):
            body = function(self.source, name)
            self.assertNotIn('objectEnumerator', body, name)

    def test_scene_contexts_and_activities_go_through_the_helper(self):
        self.assertIn('for_each_object(contexts,', function(self.source, 'scene_open_urls'))
        connect = function(self.source, 'scene_connect')
        self.assertIn('for_each_object(activities,', connect)
        self.assertLess(connect.index('if options == nil'), connect.index('URLContexts'))

    def test_scene_continue_returns_for_nil_activity(self):
        body = function(self.source, 'scene_continue')
        self.assertLess(body.index('if activity == nil'), body.index('webpageURL'))


if __name__ == '__main__':
    unittest.main()
