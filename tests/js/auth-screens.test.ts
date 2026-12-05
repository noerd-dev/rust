import { describe, expect, it, vi, beforeEach } from 'vitest'
import { defineComponent, h, reactive } from 'vue'
import AuthShell from '../../resources/js/components/auth/AuthShell.vue'
import Login from '../../resources/js/views/auth/login.vue'
import ForgotPassword from '../../resources/js/views/auth/forgot-password.vue'
import CreateTenantForm from '../../resources/js/views/create-tenant-form.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The markup the Blade auth screens rendered (AuthScreensRenderTest,
 * PasswordLoginSwitchTest, LoginTest, CreateTenantFormTest asserted it on the
 * HTML): the background image/video of the auth shell, the login form, the
 * "or" separator and the links. The texts and the brand assets are decided by
 * the server (asserted there on the Inertia page); these tests prove the views
 * render them.
 */
const page = reactive<{ props: Record<string, any> }>({ props: {} })

vi.mock('@inertiajs/vue3', () => ({
    usePage: () => page,
    Link: defineComponent({
        props: { href: { type: String, default: '' } },
        setup(props, { slots }) {
            return () => h('a', { href: props.href }, slots.default?.())
        },
    }),
}))

const stubs = { NoerdScreen: { props: ['payload'], template: '<div class="noerd-screen-stub">{{ payload.name }}</div>' } }

function branding(values: Record<string, string | null>): void {
    page.props = { noerd: { appName: 'noerd', branding: { logo: null, ...values } } }
}

const loginProps = {
    title: 'Log in to your account',
    description: 'Enter your email and password below to log in',
    loginLabel: 'Email address',
    status: null,
    loginComponents: [],
    passwordLogin: true,
    usernameLogin: false,
    forgotPasswordUrl: 'http://localhost/noerd/forgot-password',
}

describe('auth shell', () => {
    beforeEach(() => branding({}))

    it('plays the configured background video over the background image', () => {
        branding({ authBackgroundImage: '/zz/auth-background.jpg', authBackgroundVideo: '/zz/auth-background.mp4', authBackgroundVideoType: 'video/mp4' })
        const wrapper = mountInScreen(AuthShell, { title: 'T', description: 'D' })

        expect(wrapper.find('img[src="/zz/auth-background.jpg"]').exists()).toBe(true)

        const video = wrapper.find('video')
        expect(video.exists()).toBe(true)
        expect(video.attributes('poster')).toBe('/zz/auth-background.jpg')
        expect(video.attributes()).toHaveProperty('playsinline')
        expect((video.element as HTMLVideoElement).muted).toBe(true)

        const source = wrapper.find('video source')
        expect(source.attributes('src')).toBe('/zz/auth-background.mp4')
        expect(source.attributes('type')).toBe('video/mp4')
    })

    it('renders no video without a configured background video', () => {
        branding({ authBackgroundImage: '/zz/auth-background.jpg', authBackgroundVideo: null })
        const wrapper = mountInScreen(AuthShell, {})

        expect(wrapper.find('img[src="/zz/auth-background.jpg"]').exists()).toBe(true)
        expect(wrapper.find('video').exists()).toBe(false)
    })

    it('prints the title and the description it is given', () => {
        const wrapper = mountInScreen(AuthShell, { title: 'Log in to your account', description: 'Enter your email' })

        expect(wrapper.text()).toContain('Log in to your account')
        expect(wrapper.text()).toContain('Enter your email')
    })
})

describe('login view', () => {
    beforeEach(() => branding({}))

    it('submits the password form to authenticate', async () => {
        const screen = makeScreen({ login: '', password: '', remember: false }, loginProps)
        const call = vi.spyOn(screen, 'call').mockResolvedValue(undefined)
        const wrapper = mountInScreen(Login, {}, screen, { global: { stubs } })

        expect(wrapper.text()).toContain('Log in to your account')
        expect(wrapper.find('label[for="login"]').text()).toContain('Email address')
        expect(wrapper.find('input[name="login"]').attributes('type')).toBe('email')

        await wrapper.find('form').trigger('submit')
        expect(call).toHaveBeenCalledWith('authenticate')
    })

    it('renders the registered login components above the form, separated by "or"', () => {
        const screen = makeScreen({}, { ...loginProps, loginComponents: [{ name: 'noerd-test::login-slot-test' }] })
        const wrapper = mountInScreen(Login, {}, screen, { global: { stubs } })

        expect(wrapper.find('.noerd-screen-stub').text()).toBe('noerd-test::login-slot-test')
        expect(wrapper.find('[aria-hidden="true"] span').text()).toBe('or')
        expect(wrapper.find('form').exists()).toBe(true)
    })

    it('renders no separator without registered components', () => {
        const wrapper = mountInScreen(Login, {}, makeScreen({}, loginProps), { global: { stubs } })

        expect(wrapper.find('.noerd-screen-stub').exists()).toBe(false)
        expect(wrapper.text()).not.toContain(' or ')
        expect(wrapper.find('form').exists()).toBe(true)
    })

    it('shows only the login slot while the password login is switched off', () => {
        const screen = makeScreen({}, { ...loginProps, passwordLogin: false, loginComponents: [{ name: 'noerd-test::login-slot-test' }] })
        const wrapper = mountInScreen(Login, {}, screen, { global: { stubs } })

        expect(wrapper.find('.noerd-screen-stub').exists()).toBe(true)
        expect(wrapper.find('form').exists()).toBe(false)
        expect(wrapper.find('[aria-hidden="true"] span').exists()).toBe(false)
    })

    it('takes a username in a text input while usernames are switched on', () => {
        const screen = makeScreen({}, { ...loginProps, usernameLogin: true, loginLabel: 'Email address or username' })
        const wrapper = mountInScreen(Login, {}, screen, { global: { stubs } })

        expect(wrapper.find('label[for="login"]').text()).toContain('Email address or username')
        expect(wrapper.find('input[name="login"]').attributes('type')).toBe('text')
    })
})

describe('forgot-password view', () => {
    it('links back to the login', () => {
        const screen = makeScreen({ email: '' }, { title: 'Forgot password', description: 'D', status: null, loginUrl: 'http://localhost/noerd/login' })
        const wrapper = mountInScreen(ForgotPassword, {}, screen)

        expect(wrapper.text()).toContain('Forgot password')
        const link = wrapper.find('a[href="http://localhost/noerd/login"]')
        expect(link.text()).toBe('Back to login')
    })
})

describe('create-tenant-form view', () => {
    it('submits the form to createTenant', async () => {
        const screen = makeScreen({ name: '', showSuccess: false })
        const call = vi.spyOn(screen, 'call').mockResolvedValue(undefined)
        const wrapper = mountInScreen(CreateTenantForm, {}, screen)

        await wrapper.find('form').trigger('submit')
        expect(call).toHaveBeenCalledWith('createTenant')
    })
})
